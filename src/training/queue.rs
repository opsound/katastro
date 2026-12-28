//! Budgeted evaluation caching and request priority.
use super::*;
/// Grading compares equal effort, so its results have their own cache entries
/// beside each position's deepest one.
fn grading_key(position: Fingerprint) -> Fingerprint {
    position.then(&GRADE_VISITS.to_le_bytes())
}
impl Trainer {
    pub fn next_request(&mut self) -> Result<Option<Value>> {
        // Grade readiness changes on commands/replies, not each worker poll.
        if self.state.phase == Phase::Searching {
            self.advance()?;
        }
        // Keep one analysis slot available for the next interactive HumanSL reply.
        let reserve = self.state.phase == Phase::YourTurn;
        if self.pending.len() >= self.parallel_positions - usize::from(reserve) {
            return Ok(None);
        }
        Ok(self.queue.pop_front().map(|job| {
            let q = job.query.clone();
            self.pending.insert(q["id"].as_str().unwrap().into(), job);
            q
        }))
    }
    pub(super) fn query(&mut self, doc: &Document, node: usize, visits: u64) -> Result<Value> {
        self.sequence += 1;
        let id = format!("training-{}-{}", self.instance, self.sequence);
        let position = doc.position(node)?;
        position.query(&id, &[position.moves.len()], visits)
    }
    /// Request a score for each supported position of the recorded line that lacks one.
    pub(super) fn need_scores(&mut self, doc: &Document, visits: u64) -> Result<()> {
        let identities = doc.identities(&self.profile);
        let mut previous = None;
        for &node in &doc.mainline {
            // KataGo can still evaluate the prefix before mid-game setup edits.
            let Some(position) = identities[node].map(|identity| identity.key) else {
                break;
            };
            // Nodes without a move repeat the previous position.
            let repeated = previous.replace(position) == Some(position);
            let scored = self.review.library_score(&position)?;
            if !repeated && scored.is_none_or(|(_, depth)| depth < visits) {
                let query = self.query(doc, node, visits)?;
                self.queue.push_back(Job {
                    query,
                    kind: Kind::Score { position, visits },
                });
            }
        }
        Ok(())
    }
    /// Request an evaluation at the grading budget. Discovery can reuse deeper results.
    pub(super) fn need(&mut self, doc: &Document, node: usize, reuse_deeper: bool) -> Result<()> {
        let position = doc.identity(node, &self.profile)?.key;
        let key = grading_key(position);
        if self.memo.contains_key(&key)
            || self
                .queue
                .iter()
                .chain(self.pending.values())
                .any(|job| job.evaluates(key))
        {
            return Ok(());
        }
        let ordered = if reuse_deeper {
            [position, key]
        } else {
            [key, position]
        };
        for cached in ordered {
            if let Some(value) = self.review.analysis(&cached, GRADE_VISITS)?
                && (reuse_deeper || cached == key || value.visits == GRADE_VISITS)
            {
                self.memo.insert(key, value);
                return Ok(());
            }
        }
        let query = self.query(doc, node, GRADE_VISITS)?;
        self.queue.push_back(Job {
            query,
            kind: Kind::Evaluation { key, position },
        });
        Ok(())
    }
    pub(super) fn evaluated(&self, doc: &Document, node: usize) -> Result<Option<&Analysis>> {
        let position = doc.identity(node, &self.profile)?.key;
        Ok(self.memo.get(&grading_key(position)))
    }
    pub(super) fn value(&self, doc: &Document, node: usize) -> Result<&Analysis> {
        self.evaluated(doc, node)?
            .ok_or_else(|| "Training evaluation is incomplete".into())
    }
    pub(super) fn prefetch_recorded(
        &mut self,
        doc: &Document,
        index: usize,
        plies: usize,
    ) -> Result<()> {
        let end = horizon(doc, index, plies).unwrap_or(*doc.mainline.last().unwrap());
        for &node in doc.mainline.iter().skip(index) {
            self.need(doc, node, false)?;
            if node == end {
                break;
            }
        }
        Ok(())
    }
    pub(super) fn need_attempt(&mut self, doc: &Document) -> Result<()> {
        self.need(doc, doc.selected, false)?;
        let key = grading_key(doc.identity(doc.selected, &self.profile)?.key);
        // Newly played moves take priority over queued recorded-line prefetch.
        if let Some(index) = self.queue.iter().position(|job| job.evaluates(key)) {
            let job = self.queue.remove(index).unwrap();
            self.queue.push_front(job);
        }
        Ok(())
    }
}
