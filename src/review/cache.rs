//! Durable analysis components; user variations stay in the review database.
use super::*;
use crate::{
    Analysis, EngineProfile, Fingerprint,
    analysis::{LIBRARY_PREVIEW_VISITS, MIN_CACHE_VISITS},
};
use std::collections::BTreeMap;
/// Increase after changing cached data. Everything here can be recalculated, so
/// another version's cache is discarded instead of migrated.
const VERSION: i64 = 2;
pub(super) fn prepare(cache: &mut Connection) -> Result<()> {
    // Discarding a large cache takes seconds, and the app's other threads wait for it.
    cache.busy_timeout(std::time::Duration::from_secs(60))?;
    let transaction = cache.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != VERSION {
        // Quick library scores leave `result` empty until a complete analysis replaces them.
        transaction.execute_batch(
            "DROP TABLE IF EXISTS analysis;
             DROP TABLE IF EXISTS library_previews;
             DROP TABLE IF EXISTS training_games;
             CREATE TABLE analysis (key BLOB PRIMARY KEY, visits INTEGER NOT NULL, score_lead REAL NOT NULL, result TEXT);
             CREATE TABLE training_games (key BLOB PRIMARY KEY, result TEXT NOT NULL);",
        )?;
        transaction.pragma_update(None, "user_version", VERSION)?;
    }
    transaction.commit()?;
    Ok(cache.busy_timeout(BUSY_TIMEOUT)?)
}
fn read_analysis(db: &Connection, key: &Fingerprint, visits: u64) -> Result<Option<Analysis>> {
    let value: Option<Option<String>> = db
        .prepare_cached("SELECT result FROM analysis WHERE key=?1 AND visits>=?2")?
        .query_row(params![key, i64::try_from(visits)?], |row| row.get(0))
        .optional()?;
    // An unreadable result is a miss: one damaged row must not block a whole game.
    Ok(value
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .filter(|analysis: &Analysis| analysis.validate().is_ok()))
}
impl Review {
    pub fn store_library_preview(&mut self, key: &Fingerprint, analysis: &Analysis) -> Result<()> {
        if analysis.visits >= MIN_CACHE_VISITS {
            return self.store_analysis(key, analysis);
        }
        analysis.validate()?;
        if analysis.visits >= LIBRARY_PREVIEW_VISITS {
            self.cache.execute(
                "INSERT INTO analysis(key,visits,score_lead) VALUES (?1,?2,?3)
                 ON CONFLICT(key) DO UPDATE SET visits=excluded.visits, score_lead=excluded.score_lead
                 WHERE excluded.visits >= analysis.visits",
                params![key, i64::try_from(analysis.visits)?, analysis.score_lead],
            )?;
        }
        Ok(())
    }
    /// Return Black's estimated lead and the visits used for that score.
    pub fn library_score(&self, key: &Fingerprint) -> Result<Option<(f64, u64)>> {
        Ok(self
            .cache
            .prepare_cached("SELECT score_lead, visits FROM analysis WHERE key=?1")?
            .query_row([key], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))
            .optional()?)
    }
    pub fn analysis_key(&self, node: NodeId, profile: &EngineProfile) -> Result<Fingerprint> {
        let doc = self.document.as_ref().ok_or("Open an SGF first")?;
        Ok(doc.identity(node, profile)?.key)
    }
    pub fn store_analysis(&mut self, key: &Fingerprint, analysis: &Analysis) -> Result<()> {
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
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let combined = match read_analysis(&transaction, key, 0)? {
            Some(old) => old.merge(&eligible),
            None => eligible,
        };
        transaction.execute(
            "INSERT OR REPLACE INTO analysis(key,visits,score_lead,result) VALUES (?1,?2,?3,?4)",
            params![
                key,
                i64::try_from(combined.visits)?,
                combined.score_lead,
                serde_json::to_string(&combined)?
            ],
        )?;
        Ok(transaction.commit()?)
    }
    pub fn cached_analysis(&self, profile: &EngineProfile) -> Result<BTreeMap<NodeId, Analysis>> {
        let mut results = BTreeMap::new();
        if let Some(doc) = &self.document {
            for (id, identity) in doc.identities(profile).into_iter().enumerate() {
                if let Some(identity) = identity
                    && let Some(result) = self.analysis(&identity.key, 0)?
                {
                    results.insert(id, result);
                }
            }
        }
        Ok(results)
    }
    pub(crate) fn analysis(&self, key: &Fingerprint, visits: u64) -> Result<Option<Analysis>> {
        read_analysis(&self.cache, key, visits)
    }
    pub fn clear_analysis(&mut self) -> Result<()> {
        self.cache
            .execute_batch("BEGIN; DELETE FROM analysis; DELETE FROM training_games; COMMIT;")?;
        Ok(())
    }
    pub fn save_profile(&self, profile: &EngineProfile) -> Result<()> {
        self.save_setting("profile", profile)
    }
    pub fn last_profile(&self) -> Result<Option<EngineProfile>> {
        self.setting("profile")
    }
}
