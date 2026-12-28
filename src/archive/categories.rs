//! Classify the synced player's recorded games using the strongest available point estimates.
use super::{Game, rank_history};
use crate::{Color, Document, EngineProfile, Result, Review, analysis::MIN_CACHE_VISITS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Comeback,
    Blunder,
    Other,
    Pending,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Thresholds {
    pub comeback: f64,
    pub blunder: f64,
}
impl Default for Thresholds {
    fn default() -> Self {
        Self {
            comeback: 20.0,
            blunder: 20.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Evidence {
    #[default]
    Pending,
    Unavailable,
    Unscored {
        player: Color,
        won: bool,
    },
    Scored {
        player: Color,
        won: bool,
        largest_gain: f64,
        complete: bool,
        confirmed_gain: Option<f64>,
        confirmed_complete: bool,
    },
}
impl Evidence {
    pub fn provisional(self, thresholds: Thresholds) -> bool {
        let Self::Scored {
            confirmed_gain,
            confirmed_complete,
            won,
            ..
        } = self
        else {
            return false;
        };
        match self.category(thresholds) {
            Category::Comeback | Category::Blunder => {
                let limit = if won {
                    thresholds.comeback
                } else {
                    thresholds.blunder
                };
                confirmed_gain.is_none_or(|gain| gain < limit)
            }
            Category::Other => !confirmed_complete,
            _ => false,
        }
    }
    pub fn category(self, thresholds: Thresholds) -> Category {
        match self {
            Self::Scored {
                won: true,
                largest_gain,
                ..
            } if largest_gain >= thresholds.comeback => Category::Comeback,
            Self::Scored {
                won: false,
                largest_gain,
                ..
            } if largest_gain >= thresholds.blunder => Category::Blunder,
            Self::Scored { complete: true, .. } => Category::Other,
            Self::Unavailable => Category::Unavailable,
            _ => Category::Pending,
        }
    }
    pub fn won(self) -> Option<bool> {
        self.outcome().map(|(_, won)| won)
    }

    pub(super) fn outcome(self) -> Option<(Color, bool)> {
        match self {
            Self::Unscored { player, won } | Self::Scored { player, won, .. } => {
                Some((player, won))
            }
            _ => None,
        }
    }
}

pub(crate) fn winner_and_reason(result: &str) -> Option<(Color, &str)> {
    let value = result.trim();
    for (prefix, color) in [
        ("B+", Color::Black),
        ("W+", Color::White),
        ("Black won by ", Color::Black),
        ("White won by ", Color::White),
    ] {
        if let Some((start, reason)) = value.split_at_checked(prefix.len())
            && start.eq_ignore_ascii_case(prefix)
        {
            return Some((color, reason.trim()));
        }
    }
    None
}

pub fn classify(
    review: &Review,
    game: &Game,
    account: &str,
    profile: Option<&EngineProfile>,
) -> Result<Category> {
    Ok(evidence(review, game, account, profile)?.category(Thresholds::default()))
}

/// Read the recorded loser's greatest gain once so each threshold can be applied in memory.
pub fn evidence(
    review: &Review,
    game: &Game,
    account: &str,
    profile: Option<&EngineProfile>,
) -> Result<Evidence> {
    let account = account.trim().to_lowercase();
    if account.is_empty() {
        return Ok(Evidence::Unavailable);
    }
    let doc = Document::parse(&std::fs::read(&game.path)?)?;
    let root = &doc.nodes[0];
    let property = |name| root.property(name).map(str::trim).filter(|s| !s.is_empty());
    let Some((winner, _)) = winner_and_reason(property("RE").unwrap_or(&game.result)) else {
        return Ok(Evidence::Unavailable);
    };

    let owns = |name, indexed: &str| {
        if let Some(name) = property(name) {
            name.to_lowercase() == account
        } else {
            indexed.trim().to_lowercase() == account
                || rank_history::player(indexed).0.to_lowercase() == account
        }
    };
    let owner = match (owns("PB", &game.black), owns("PW", &game.white)) {
        (true, false) => Color::Black,
        (false, true) => Color::White,
        _ => return Ok(Evidence::Unavailable),
    };
    let won = winner == owner;
    let Some(profile) = profile else {
        return Ok(Evidence::Unscored { player: owner, won });
    };
    // One read transaction keeps the starting score and the rest of the recorded
    // line consistent when a worker refines positions during the scan.
    let _transaction = review.cache.unchecked_transaction()?;
    let identities = doc.identities(profile);
    let score = |node: usize| match identities[node] {
        Some(identity) => review.library_score(&identity.key),
        None => Ok(None),
    };
    let Some((start, start_visits)) = score(doc.mainline[0])? else {
        return Ok(Evidence::Unscored { player: owner, won });
    };
    let mut complete = true;
    let mut largest_gain: f64 = 0.0;
    let mut confirmed_complete = start_visits >= MIN_CACHE_VISITS;
    let mut confirmed_gain = confirmed_complete.then_some(0.0_f64);
    for &node in &doc.mainline[1..] {
        match score(node)? {
            Some((value, visits)) => {
                let gain = winner.other().perspective(value - start);
                largest_gain = largest_gain.max(gain);
                if visits < MIN_CACHE_VISITS {
                    confirmed_complete = false;
                } else if let Some(best) = &mut confirmed_gain {
                    *best = best.max(gain);
                }
            }
            None => {
                complete = false;
                confirmed_complete = false;
            }
        }
    }
    Ok(Evidence::Scored {
        player: owner,
        won,
        largest_gain,
        complete,
        confirmed_gain,
        confirmed_complete,
    })
}
