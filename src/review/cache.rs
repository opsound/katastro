//! Durable analysis components; user variations stay in the review database.
use super::*;
use crate::{
    Analysis, EngineProfile,
    analysis::{LIBRARY_PREVIEW_VISITS, MIN_CACHE_VISITS},
};
use std::collections::BTreeMap;
fn read_analysis(db: &Connection, key: &str, visits: u64) -> Result<Option<Analysis>> {
    let value: Option<String> = db
        .prepare_cached("SELECT result FROM analysis WHERE key=?1 AND visits>=?2")?
        .query_row(params![key, i64::try_from(visits)?], |row| row.get(0))
        .optional()?;
    value
        .map(|json| {
            let value: Analysis = serde_json::from_str(&json)?;
            value.validate()?;
            Ok(value)
        })
        .transpose()
}
impl Review {
    pub fn store_library_preview(&mut self, key: &str, analysis: &Analysis) -> Result<()> {
        if analysis.visits >= MIN_CACHE_VISITS {
            return self.store_analysis(key, analysis);
        }
        analysis.validate()?;
        if analysis.visits >= LIBRARY_PREVIEW_VISITS {
            self.cache.execute(
                "INSERT INTO library_previews(key,visits,score_lead)
                 SELECT ?1,?2,?3 WHERE NOT EXISTS (SELECT 1 FROM analysis WHERE key=?1 AND visits>=?4)
                 ON CONFLICT(key) DO UPDATE SET visits=excluded.visits, score_lead=excluded.score_lead
                 WHERE excluded.visits >= library_previews.visits",
                params![key, analysis.visits as i64, analysis.score_lead, MIN_CACHE_VISITS as i64],
            )?;
        }
        Ok(())
    }
    /// Return Black's estimated lead and the visits used for that score.
    pub fn library_score(&self, key: &str) -> Result<Option<(f64, u64)>> {
        let mut scores = self.cache.prepare_cached(
            "SELECT json_extract(result, '$.score_lead'), visits FROM analysis WHERE key=?1 AND visits>=?2
             UNION ALL SELECT score_lead, visits FROM library_previews WHERE key=?1 LIMIT 1",
        )?;
        Ok(scores
            .query_row(params![key, MIN_CACHE_VISITS as i64], |row| {
                Ok((row.get(0)?, row.get::<_, i64>(1)? as u64))
            })
            .optional()?)
    }
    pub fn analysis_key(&self, node: NodeId, profile: &EngineProfile) -> Result<String> {
        let position = self
            .document
            .as_ref()
            .ok_or("Open an SGF first")?
            .position(node)?;
        position.analysis_key(profile)
    }
    pub fn store_analysis(&mut self, key: &str, analysis: &Analysis) -> Result<()> {
        analysis.validate()?;
        if analysis.visits < MIN_CACHE_VISITS {
            return Ok(());
        }
        let mut eligible = analysis.clone();
        if eligible.ownership_depth() < MIN_CACHE_VISITS {
            eligible.ownership.clear();
            eligible.ownership_visits = 0;
        }
        // Merge completed components under a write lock, including when another app
        // or review is updating the same cache. A quick map cannot downgrade a chart.
        let transaction = self
            .cache
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let combined = if let Some(old) = read_analysis(&transaction, key, 0)? {
            old.merge(&eligible)
        } else {
            eligible
        };
        transaction.execute("INSERT INTO analysis(key,visits,result) VALUES (?1,?2,?3) ON CONFLICT(key) DO UPDATE SET visits=excluded.visits,result=excluded.result WHERE excluded.visits >= analysis.visits",params![key,i64::try_from(combined.visits)?,serde_json::to_string(&combined)?])?;
        transaction.execute("DELETE FROM library_previews WHERE key=?1", [key])?;
        transaction.commit()?;
        Ok(())
    }
    pub fn cached_analysis(&self, profile: &EngineProfile) -> Result<BTreeMap<NodeId, Analysis>> {
        let mut results = BTreeMap::new();
        if let Some(doc) = &self.document {
            for id in 0..doc.nodes.len() {
                let Ok(key) = self.analysis_key(id, profile) else {
                    continue;
                };
                if let Some(result) = self.analysis(&key, 0)? {
                    results.insert(id, result);
                }
            }
        }
        Ok(results)
    }
    pub(crate) fn analysis(&self, key: &str, visits: u64) -> Result<Option<Analysis>> {
        read_analysis(&self.cache, key, visits)
    }
    pub fn clear_analysis(&mut self) -> Result<()> {
        self.cache
            .execute_batch("BEGIN; DELETE FROM analysis; DELETE FROM library_previews; DELETE FROM training_games; COMMIT;")?;
        Ok(())
    }
    pub fn save_profile(&self, profile: &EngineProfile) -> Result<()> {
        self.save_setting("profile", profile)
    }
    pub fn last_profile(&self) -> Result<Option<EngineProfile>> {
        self.setting("profile")
    }
}
