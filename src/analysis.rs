use crate::{Document, Fingerprint, Move, Node, NodeId, Result, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
mod protocol;
pub const MIN_CACHE_VISITS: u64 = 64;
pub const LIBRARY_PREVIEW_VISITS: u64 = 8;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuggestedMove {
    pub point: Option<crate::Point>,
    pub visits: u64,
    pub winrate: Option<f64>,
    pub score_lead: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub visits: u64,
    pub winrate: f64,
    pub score_lead: f64,
    pub suggestions: Vec<SuggestedMove>,
    /// Row-major expected ownership, from Black's perspective, or empty.
    pub ownership: Vec<f64>,
    /// Effort behind the ownership map, which can differ from the chart's.
    pub ownership_visits: u64,
}
impl Analysis {
    pub fn ownership_depth(&self) -> u64 {
        if self.ownership.is_empty() {
            0
        } else {
            self.ownership_visits
        }
    }
    pub(crate) fn merge(&self, incoming: &Self) -> Self {
        let mut result = if incoming.visits >= self.visits {
            incoming.clone()
        } else {
            self.clone()
        };
        let ownership = if incoming.ownership_depth() >= self.ownership_depth() {
            incoming
        } else {
            self
        };
        result.ownership = ownership.ownership.clone();
        result.ownership_visits = ownership.ownership_depth();
        result
    }
    pub fn validate(&self) -> Result<()> {
        if self.visits == 0
            || !self.winrate.is_finite()
            || !(0.0..=1.0).contains(&self.winrate)
            || !self.score_lead.is_finite()
        {
            return Err("Invalid analysis result".into());
        }
        for suggestion in &self.suggestions {
            if suggestion
                .winrate
                .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
                || suggestion.score_lead.is_some_and(|v| !v.is_finite())
            {
                return Err("Invalid suggested move evaluation".into());
            }
        }
        if self
            .ownership
            .iter()
            .any(|v| !v.is_finite() || !(-1.0..=1.0).contains(v))
        {
            return Err("Invalid ownership estimate".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineProfile {
    pub model: String,
    pub engine: String,
    pub settings: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub board_x_size: usize,
    pub board_y_size: usize,
    pub rules: String,
    pub komi: f64,
    pub initial_stones: Vec<(String, String)>,
    pub initial_player: String,
    pub moves: Vec<(String, String)>,
}
impl Position {
    /// Ask KataGo about these turns of the game leading to this position.
    pub(crate) fn query(&self, id: &str, turns: &[usize], visits: u64) -> Result<Value> {
        let mut query = serde_json::to_value(self)?;
        query["id"] = json!(id);
        query["analyzeTurns"] = json!(turns);
        query["maxVisits"] = json!(visits);
        Ok(query)
    }
}
/// A position's turn within an engine query, and its key in the analysis cache.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Identity {
    pub turn: usize,
    pub key: Fingerprint,
}
impl Identity {
    fn after(self, played: Move) -> Self {
        let [x, y] = played
            .point
            .map_or([u8::MAX; 2], |p| [p.x as u8, p.y as u8]);
        Self {
            turn: self.turn + 1,
            key: self.key.then(&[played.color.index() as u8, x, y]),
        }
    }
}
const SETUP_EDIT: &str =
    "Analysis of setup edits after the root is not supported; review and export remain available";
fn edits_setup(node: &Node) -> bool {
    ["AB", "AW", "AE", "PL"]
        .iter()
        .any(|property| node.props.contains_key(*property))
}
impl Document {
    fn root_identity(&self, profile: &EngineProfile) -> Result<Identity> {
        let start = Identity {
            turn: 0,
            key: Fingerprint::of(&(profile, self.starting_position()?))?,
        };
        Ok(self.nodes[0].played.map_or(start, |m| start.after(m)))
    }
    fn next_identity(&self, before: Identity, node: NodeId) -> Option<Identity> {
        let node = &self.nodes[node];
        (!edits_setup(node)).then(|| node.played.map_or(before, |m| before.after(m)))
    }
    pub(crate) fn identity(&self, node: NodeId, profile: &EngineProfile) -> Result<Identity> {
        self.path(node)?[1..]
            .iter()
            .try_fold(self.root_identity(profile)?, |id, &node| {
                self.next_identity(id, node)
            })
            .ok_or_else(|| SETUP_EDIT.into())
    }
    /// Identify every position in one walk of the tree. KataGo cannot evaluate those
    /// after a mid-game setup edit, so they have no identity.
    pub(crate) fn identities(&self, profile: &EngineProfile) -> Vec<Option<Identity>> {
        let root = self.root_identity(profile).ok();
        let mut identities: Vec<Option<Identity>> = Vec::with_capacity(self.nodes.len());
        for (id, node) in self.nodes.iter().enumerate() {
            identities.push(match node.parent {
                None => root,
                Some(parent) => {
                    identities[parent].and_then(|before| self.next_identity(before, id))
                }
            });
        }
        identities
    }
    /// Everything KataGo needs before the first move.
    fn starting_position(&self) -> Result<Position> {
        let initial = self.initial_board()?;
        let initial_stones = initial
            .cells
            .iter()
            .enumerate()
            .filter_map(|(i, color)| {
                color.map(|color| {
                    (
                        color.code().into(),
                        crate::Point::new(i % self.size, i / self.size).gtp(self.size),
                    )
                })
            })
            .collect();
        Ok(Position {
            board_x_size: self.size,
            board_y_size: self.size,
            rules: self.rules.clone(),
            komi: self.komi,
            initial_stones,
            initial_player: initial.next.code().into(),
            moves: Vec::new(),
        })
    }
    pub fn position(&self, node: NodeId) -> Result<Position> {
        let path = self.path(node)?;
        if path[1..].iter().any(|id| edits_setup(&self.nodes[*id])) {
            return Err(SETUP_EDIT.into());
        }
        let mut position = self.starting_position()?;
        position.moves = path
            .iter()
            .filter_map(|id| self.nodes[*id].played)
            .map(|m| {
                (
                    m.color.code().into(),
                    m.point.map(|p| p.gtp(self.size)).unwrap_or("pass".into()),
                )
            })
            .collect();
        Ok(position)
    }
    pub fn source_identity(&self) -> Result<String> {
        let nodes: Vec<_> = self
            .nodes
            .iter()
            .map(|node| {
                let props: BTreeMap<_, _> = node
                    .props
                    .iter()
                    .filter(|(key, _)| matches!(key.as_str(), "AB" | "AW" | "AE" | "PL" | "HA"))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                (node.parent, node.children.clone(), node.played, props)
            })
            .collect();
        Ok(digest(&serde_json::to_vec(&(
            self.size,
            &self.rules,
            self.komi,
            nodes,
        ))?))
    }
}
