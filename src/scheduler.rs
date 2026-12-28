use crate::engine::AnalysisSettings;
use crate::{
    Analysis, Document, EngineProfile, Fingerprint, NodeId, Result,
    analysis::{Identity, MIN_CACHE_VISITS},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug)]
pub struct Target {
    pub node: NodeId,
    pub key: Fingerprint,
}
/// Why a search runs, which decides its engine priority and what may cancel it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    /// The first cheap look at the whole played line.
    Coverage,
    /// Deeper background searches.
    Refinement,
    /// The position on the board.
    Interactive,
}
impl Purpose {
    fn priority(self) -> i64 {
        match self {
            Self::Interactive => 100,
            Self::Coverage => 0,
            Self::Refinement => -10,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Request {
    pub id: String,
    pub query: Value,
    pub targets: BTreeMap<usize, Vec<Target>>,
    pub visits: u64,
    purpose: Purpose,
}
impl Request {
    fn maps_ownership(&self) -> bool {
        self.visits > 1 || self.purpose == Purpose::Interactive
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cancellation {
    pub id: String,
    pub turns: Vec<usize>,
}
pub struct Scheduler {
    pub values: BTreeMap<NodeId, Analysis>,
    doc: Document,
    /// Aligned with the document's nodes; none where KataGo cannot evaluate.
    identities: Vec<Option<Identity>>,
    profile: EngineProfile,
    generation: u64,
    sequence: u64,
    inflight: BTreeMap<String, Request>,
    failed: BTreeSet<NodeId>,
    interactive: Option<NodeId>,
    settings: AnalysisSettings,
}
impl Scheduler {
    pub fn with_settings(mut self, settings: &AnalysisSettings) -> Result<Self> {
        settings.validate()?;
        self.settings = settings.clone();
        Ok(self)
    }
    fn limit(&self) -> u64 {
        self.settings.max_visits.unwrap_or(i64::MAX as u64)
    }
    pub fn new(
        generation: u64,
        doc: Document,
        profile: EngineProfile,
        values: BTreeMap<NodeId, Analysis>,
    ) -> Self {
        let interactive = values
            .get(&doc.selected)
            .filter(|v| v.visits >= MIN_CACHE_VISITS)
            .map(|_| doc.selected);
        Self {
            values,
            identities: doc.identities(&profile),
            doc,
            profile,
            generation,
            sequence: 0,
            inflight: BTreeMap::new(),
            failed: BTreeSet::new(),
            interactive,
            settings: AnalysisSettings::default(),
        }
    }
    fn request(&mut self, nodes: &[NodeId], visits: u64, purpose: Purpose) -> Result<Request> {
        let last = *nodes.last().ok_or("Empty analysis request")?;
        let mut targets: BTreeMap<usize, Vec<Target>> = BTreeMap::new();
        for &node in nodes {
            let Identity { turn, key } = self.identities[node].ok_or("Unsupported position")?;
            targets.entry(turn).or_default().push(Target { node, key });
        }
        self.sequence += 1;
        let id = format!("{}-{}", self.generation, self.sequence);
        let turns: Vec<_> = targets.keys().copied().collect();
        let query = self.doc.position(last)?.query(&id, &turns, visits)?;
        let mut request = Request {
            id,
            query,
            targets,
            visits,
            purpose,
        };
        request.query["priority"] = json!(purpose.priority());
        request.query["includeOwnership"] = json!(request.maps_ownership());
        request.query["includePolicy"] = json!(visits == 1);
        request.query["analysisPVLen"] = json!(1);
        if visits > 1 {
            request.query["reportDuringSearchEvery"] = json!(0.2);
        }
        self.inflight.insert(request.id.clone(), request.clone());
        Ok(request)
    }
    pub fn next_request(&mut self) -> Result<Option<Request>> {
        if let Some(node) = self.interactive.take() {
            let current = self.values.get(&node).map_or(0, |v| v.visits);
            let missing_ownership = self
                .values
                .get(&node)
                .is_none_or(|v| v.ownership.is_empty());
            if (current < self.limit() || missing_ownership)
                && !self.unavailable(node)
                && !self.inflight.values().any(|r| {
                    r.maps_ownership() && r.targets.values().flatten().any(|t| t.node == node)
                })
            {
                return self
                    .request(
                        &[node],
                        if current == 0 {
                            1
                        } else if current < MIN_CACHE_VISITS || missing_ownership {
                            MIN_CACHE_VISITS
                        } else {
                            budgets(self.limit())
                                .find(|v| *v > current)
                                .unwrap_or(i64::MAX as u64)
                        },
                        Purpose::Interactive,
                    )
                    .map(Some);
            }
        }
        // The initial multi-position coverage request stays cheap and uninterrupted.
        // Count unfinished positions, including individual turns of a shared query.
        if self
            .inflight
            .values()
            .any(|r| r.purpose == Purpose::Coverage)
            || self.pending() >= self.settings.parallel_positions
        {
            return Ok(None);
        }
        let pending: BTreeSet<_> = self
            .inflight
            .values()
            .flat_map(|r| r.targets.values().flatten().map(|t| t.node))
            .collect();
        let missing: Vec<_> = self
            .doc
            .mainline
            .iter()
            .copied()
            .filter(|id| !self.values.contains_key(id) && !self.unavailable(*id))
            .collect();
        if !missing.is_empty() {
            let ready: Vec<_> = missing
                .into_iter()
                .filter(|id| !pending.contains(id))
                .collect();
            return if ready.is_empty() {
                Ok(None)
            } else {
                self.request(&ready, 1, Purpose::Coverage).map(Some)
            };
        }
        // Existing peers finish, but don't add competition to quick foreground
        // refinement. The cheap chart pass above remains independent of selection.
        if self
            .inflight
            .values()
            .any(|r| r.purpose == Purpose::Interactive && r.visits <= MIN_CACHE_VISITS)
        {
            return Ok(None);
        }
        // SGF import normally numbers the entire played line before any variation.
        let first_possible_variation = self
            .doc
            .mainline
            .iter()
            .enumerate()
            .position(|(id, played)| id != *played)
            .unwrap_or(self.doc.mainline.len());
        for visits in budgets(self.limit()) {
            let ready = |id: &NodeId| {
                !self.unavailable(*id)
                    && !pending.contains(id)
                    && self.values.get(id).map_or(0, |v| v.visits) < visits
            };
            let nodes: Vec<_> = self
                .doc
                .mainline
                .iter()
                .copied()
                .filter(ready)
                .take(self.settings.parallel_positions - self.pending())
                .collect();
            if !nodes.is_empty() {
                return self.request(&nodes, visits, Purpose::Refinement).map(Some);
            }
            if let Some(node) = (first_possible_variation..self.doc.nodes.len()).find(ready) {
                return self.request(&[node], visits, Purpose::Refinement).map(Some);
            }
            // Finish reusable coverage before deeper searches compete with its tail.
            if visits == MIN_CACHE_VISITS
                && self.inflight.values().any(|r| r.visits <= MIN_CACHE_VISITS)
            {
                return Ok(None);
            }
        }
        Ok(None)
    }
    pub fn accept(&mut self, reply: &Value) -> Result<Vec<(Target, Analysis)>> {
        let Some(id) = reply.get("id").and_then(Value::as_str) else {
            return Err("Engine reply has no request ID".into());
        };
        if reply.get("action").is_some() || reply.get("warning").is_some() {
            return Ok(Vec::new());
        }
        let Some(request) = self.inflight.get_mut(id) else {
            return Ok(Vec::new());
        };
        if let Some(error) = reply.get("error") {
            for target in request.targets.values().flatten() {
                self.failed.insert(target.node);
            }
            self.inflight.remove(id);
            return Err(format!("KataGo: {error}").into());
        }
        let turn = reply
            .get("turnNumber")
            .and_then(Value::as_u64)
            .ok_or("Engine reply has no turn number")? as usize;
        let Some(targets) = request.targets.get(&turn).cloned() else {
            return Ok(Vec::new());
        };
        let final_reply = reply.get("isDuringSearch").and_then(Value::as_bool) == Some(false);
        let result = if reply.get("noResults").and_then(Value::as_bool) == Some(true) {
            None
        } else {
            let analysis = Analysis::from_reply(reply, self.doc.size)?;
            Some(analysis)
        };
        let mut accepted = Vec::new();
        if let Some(value) = result {
            for target in &targets {
                let old = self.values.get(&target.node);
                let persistable_response =
                    old.is_none_or(|old| value.visits >= old.visits) || !value.ownership.is_empty();
                let combined = old.map_or_else(|| value.clone(), |old| old.merge(&value));
                self.values.insert(target.node, combined);
                if persistable_response {
                    // Return the actual response for final-result caching. The display
                    // can contain earlier streamed components that are not complete.
                    accepted.push((target.clone(), value.clone()));
                }
            }
        } else if final_reply {
            for target in &targets {
                self.failed.insert(target.node);
            }
        }
        if final_reply {
            if (!self.doc.mainline.contains(&self.doc.selected)
                || request.purpose == Purpose::Interactive)
                && targets.iter().any(|t| t.node == self.doc.selected)
                && self
                    .values
                    .get(&self.doc.selected)
                    .is_some_and(|v| v.visits < MIN_CACHE_VISITS)
            {
                self.interactive = Some(self.doc.selected);
            }
            request.targets.remove(&turn);
            if request.targets.is_empty() {
                self.inflight.remove(id);
            }
        }
        Ok(accepted)
    }
    pub fn select(&mut self, doc: Document) -> Vec<Cancellation> {
        let quick = self
            .values
            .get(&doc.selected)
            .is_none_or(|v| v.visits < MIN_CACHE_VISITS);
        let mut canceled: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for request in self
            .inflight
            .values()
            .filter(|r| r.purpose != Purpose::Coverage)
        {
            let turns: Vec<_> = request
                .targets
                .iter()
                .filter_map(|(turn, targets)| {
                    (request.purpose == Purpose::Interactive
                        || (quick && request.visits <= 8)
                        || targets.iter().any(|t| t.node == doc.selected))
                    .then_some(*turn)
                })
                .collect();
            if !turns.is_empty() {
                canceled.insert(request.id.clone(), turns);
            }
        }
        // Reclaim just one position when the retained searches fill the engine.
        // Cancellation is per turn, so other positions in that query still finish.
        if self.pending() - canceled.values().map(Vec::len).sum::<usize>()
            >= self.settings.parallel_positions
        {
            for request in self
                .inflight
                .values()
                .rev()
                .filter(|r| r.purpose != Purpose::Coverage)
            {
                if let Some(turn) = request.targets.keys().rev().find(|turn| {
                    canceled
                        .get(&request.id)
                        .is_none_or(|turns| !turns.contains(turn))
                }) {
                    canceled.entry(request.id.clone()).or_default().push(*turn);
                    break;
                }
            }
        }
        for (id, turns) in &canceled {
            if let Some(request) = self.inflight.get_mut(id) {
                request.targets.retain(|turn, _| !turns.contains(turn));
            }
        }
        self.inflight.retain(|_, r| !r.targets.is_empty());
        self.interactive = Some(doc.selected);
        if doc.nodes.len() != self.identities.len() {
            self.identities = doc.identities(&self.profile);
        }
        self.doc = doc;
        canceled
            .into_iter()
            .map(|(id, turns)| Cancellation { id, turns })
            .collect()
    }
    pub fn pending(&self) -> usize {
        self.inflight.values().map(|r| r.targets.len()).sum()
    }
    pub fn request_ids(&self) -> Vec<String> {
        self.inflight.keys().cloned().collect()
    }
    pub fn coverage(&self) -> (usize, usize) {
        (
            self.doc
                .mainline
                .iter()
                .filter(|id| self.values.contains_key(id))
                .count(),
            self.doc.mainline.len(),
        )
    }
    pub fn is_complete(&self) -> bool {
        self.inflight.is_empty()
            && self.interactive.is_none()
            && (0..self.doc.nodes.len()).all(|id| {
                self.unavailable(id)
                    || self
                        .values
                        .get(&id)
                        .is_some_and(|v| v.visits >= self.limit())
            })
    }
    /// KataGo cannot evaluate the position, or already failed to.
    fn unavailable(&self, node: NodeId) -> bool {
        self.identities[node].is_none() || self.failed.contains(&node)
    }
    /// Whether the played line contains positions that KataGo cannot evaluate.
    pub fn unsupported(&self) -> bool {
        self.doc
            .mainline
            .iter()
            .any(|id| self.identities[*id].is_none())
    }
}

fn budgets(limit: u64) -> impl Iterator<Item = u64> {
    [1, 8]
        .into_iter()
        .chain(std::iter::successors(Some(64u64), |v| {
            v.checked_mul(4).filter(|v| *v <= i64::MAX as u64)
        }))
        .take_while(move |v| *v < limit)
        .chain(std::iter::once(limit))
}
