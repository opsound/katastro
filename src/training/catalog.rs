//! Derived discovery results live with the evictable analysis, not user progress.
use super::*;
use rand::seq::SliceRandom;
use rusqlite::OptionalExtension;

pub(super) struct Game {
    doc: Document,
    /// Coarse point losses awaiting confirmation, once the recorded line has scores.
    losses: Option<VecDeque<usize>>,
    key: Fingerprint,
    entry: Entry,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Candidate {
    pub index: usize,
    pub group: String,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Entry {
    pub candidates: Vec<Candidate>,
    pub complete: bool,
}
impl Entry {
    pub fn key(doc: &Document, account: &str, profile: &EngineProfile) -> Result<Fingerprint> {
        Fingerprint::of(&(
            doc.source_identity()?,
            &doc.mainline,
            account.to_lowercase(),
            player_color(doc, account),
            profile,
        ))
    }
    pub fn load(db: &Connection, key: &Fingerprint) -> Result<Self> {
        let value: Option<String> = db
            .query_row(
                "SELECT result FROM training_games WHERE key=?1",
                [key],
                |r| r.get(0),
            )
            .optional()?;
        // This index can be rebuilt, so an unreadable entry starts over.
        Ok(value
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }
    pub fn save(&self, db: &Connection, key: &Fingerprint) -> Result<()> {
        db.execute("INSERT INTO training_games(key,result) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET result=excluded.result", params![key,serde_json::to_string(self)?])?;
        Ok(())
    }
}

impl Trainer {
    /// Give Games a provisional score at every supported position on the recorded line.
    pub fn preview_game(&mut self, source: &Path) -> Result<()> {
        self.screen_game_at(source, LIBRARY_PREVIEW_VISITS)
    }

    /// Screen the recorded line for shared library statistics and training discovery.
    pub fn screen_game(&mut self, source: &Path) -> Result<()> {
        self.screen_game_at(source, SCREEN_VISITS)
    }

    fn screen_game_at(&mut self, source: &Path, visits: u64) -> Result<()> {
        self.cancel();
        let Some(doc) = std::fs::read(source)
            .ok()
            .and_then(|bytes| Document::parse(&bytes).ok())
        else {
            return Ok(());
        };
        self.state.phase = Phase::Screening;
        self.state.status = format!("Screening library games · {visits} visits per position");
        self.need_scores(&doc, visits)?;
        self.advance()
    }

    /// Prepare every candidate without starting an attempt or loading HumanSL.
    /// Refresh uses the latest compatible review values, including deeper searches.
    pub fn prepare(&mut self, games: Vec<PathBuf>, account: String, refresh: bool) -> Result<()> {
        self.initialize(
            games,
            account,
            Settings {
                moves: 1,
                ..Settings::default()
            },
        )?;
        self.preparing = true;
        self.refresh = refresh;
        self.advance()
    }
    fn read_game(&self, path: &Path) -> Option<Document> {
        let doc = Document::parse(&std::fs::read(path).ok()?).ok()?;
        (player_color(&doc, &self.account).is_some() && doc.position(*doc.mainline.last()?).is_ok())
            .then_some(doc)
    }
    fn eligible(&self, doc: &Document, candidate: &Candidate) -> Result<bool> {
        let key = self.problem_key(doc, candidate.index)?;
        Ok(
            horizon(doc, candidate.index, self.settings.moves * 2).is_some()
                && !self.seen.contains(&candidate.group)
                && (self.settings.include_completed || !self.completed(&key, &candidate.group)?),
        )
    }
    pub(super) fn find_prepared(&mut self) -> Result<()> {
        // Look across the selected library before starting any new engine work.
        let mut games = self.library.clone();
        games.shuffle(&mut self.rng);
        self.games = games.clone().into();
        for path in games {
            let Some(doc) = self.read_game(&path) else {
                continue;
            };
            let key = Entry::key(&doc, &self.account, &self.profile)?;
            let entry = Entry::load(&self.review.cache, &key)?;
            for candidate in entry.candidates {
                if self.eligible(&doc, &candidate)? {
                    return self.start_problem(doc, candidate);
                }
            }
        }
        self.advance()
    }
    pub(super) fn search_next(&mut self) -> Result<()> {
        let Some(mut game) = self.game.take() else {
            return self.open_next_game();
        };
        if let Some(index) = self.confirming.take()
            && self.confirmed_loss(&game.doc, index)? >= MAJOR_LOSS
            && let Some(candidate) = self.candidate(&game.doc, index)?
        {
            game.entry.candidates.push(candidate.clone());
            game.entry.save(&self.review.cache, &game.key)?;
            if !self.preparing && self.eligible(&game.doc, &candidate)? {
                return self.start_problem(game.doc, candidate);
            }
        }
        if game.losses.is_none() {
            game.losses = Some(self.screened_losses(&game.doc)?);
        }
        if let Some(index) = game.losses.as_mut().and_then(VecDeque::pop_front) {
            self.confirming = Some(index);
            for &node in &game.doc.mainline[index..=index + 1] {
                self.need(&game.doc, node, self.preparing)?;
            }
            self.game = Some(game);
        } else {
            game.entry.complete = true;
            game.entry.save(&self.review.cache, &game.key)?;
            self.warm_recorded(&game.doc, &game.entry)?;
        }
        Ok(())
    }
    fn open_next_game(&mut self) -> Result<()> {
        let Some(path) = self.games.pop_front() else {
            self.state.phase = Phase::Idle;
            self.state.status = if self.preparing {
                format!(
                    "Training discovery complete · {} games checked",
                    self.scanned
                )
            } else {
                format!(
                    "No more qualifying positions in {} games ({} unreadable, unsupported, or for another player). Try more recent games or a shorter attempt.",
                    self.scanned, self.skipped
                )
            };
            return Ok(());
        };
        self.scanned += 1;
        self.state.status = format!(
            "Finding point losses · game {} · {GRADE_VISITS}-visit confirmation",
            self.scanned
        );
        let Some(doc) = self.read_game(&path) else {
            self.skipped += 1;
            return Ok(());
        };
        let key = Entry::key(&doc, &self.account, &self.profile)?;
        let entry = if self.refresh {
            Entry::default()
        } else {
            Entry::load(&self.review.cache, &key)?
        };
        if entry.complete {
            return self.warm_recorded(&doc, &entry);
        }
        // An interrupted refresh must not leave the previous index marked complete.
        let entry = Entry::default();
        entry.save(&self.review.cache, &key)?;
        self.need_scores(&doc, SCREEN_VISITS)?;
        self.game = Some(Game {
            doc,
            losses: None,
            key,
            entry,
        });
        Ok(())
    }
    /// The player's recorded moves that may lose enough points, largest loss first.
    fn screened_losses(&self, doc: &Document) -> Result<VecDeque<usize>> {
        let color = player_color(doc, &self.account).ok_or("Unknown player")?;
        let identities = doc.identities(&self.profile);
        let turns = doc.mainline_turns()?;
        let scores = doc
            .mainline
            .iter()
            .map(|&node| {
                let position = identities[node].ok_or("Unsupported position")?.key;
                let (score, _) = self
                    .review
                    .library_score(&position)?
                    .ok_or("Training evaluation is incomplete")?;
                Ok(color.perspective(score))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut losses: Vec<_> = scores
            .windows(2)
            .enumerate()
            .map(|(index, pair)| (index, pair[0] - pair[1]))
            .filter(|&(index, loss)| {
                let played = doc.nodes[doc.mainline[index + 1]].played;
                loss >= SCREEN_LOSS
                    && turns[index] == color
                    && played.is_some_and(|m| m.color == color)
                    && horizon(doc, index, 2).is_some()
            })
            .collect();
        losses.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(losses.into_iter().map(|(index, _)| index).collect())
    }
    fn confirmed_loss(&self, doc: &Document, index: usize) -> Result<f64> {
        let color = player_color(doc, &self.account).ok_or("Unknown player")?;
        let before = score(self.value(doc, doc.mainline[index])?, color);
        Ok(before - score(self.value(doc, doc.mainline[index + 1])?, color))
    }
    fn warm_recorded(&mut self, doc: &Document, entry: &Entry) -> Result<()> {
        if self.preparing && !self.refresh {
            // Discovery can use deeper review values. Grading retains its own
            // requested-budget cache; do not carry discovery aliases into it.
            self.memo.clear();
            let plies = Settings::default().moves * 2;
            let mut warmed = HashSet::new();
            // Prefer a full default attempt; retain a shorter occurrence when needed.
            for candidate in entry
                .candidates
                .iter()
                .filter(|c| horizon(doc, c.index, plies).is_some())
                .chain(&entry.candidates)
            {
                if warmed.insert(&candidate.group) {
                    self.prefetch_recorded(doc, candidate.index, plies)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn problem_key(&self, doc: &Document, index: usize) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(
            POLICY,
            self.account.to_lowercase(),
            doc.source_identity()?,
            doc.position(doc.mainline[index])?,
            &self.profile,
        ))?))
    }
    fn completed(&self, key: &str, group: &str) -> Result<bool> {
        Ok(self.review.reviews.query_row("SELECT EXISTS(SELECT 1 FROM training_attempts WHERE (problem=?1 OR group_key=?2) AND outcome IN ('passed','given-up'))",[key, group],|r|r.get(0))?)
    }
    fn candidate(&self, doc: &Document, index: usize) -> Result<Option<Candidate>> {
        let value = self.value(doc, doc.mainline[index])?;
        let Some(best) = value.suggestions.iter().find(|m| m.visits > 0) else {
            return Ok(None);
        };
        // A played/captured intersection can become a new opportunity later.
        let last_played = best.point.and_then(|point| {
            doc.mainline[..=index].iter().rposition(|id| {
                doc.nodes[*id]
                    .played
                    .is_some_and(|m| m.point == Some(point))
            })
        });
        let group = digest(&serde_json::to_vec(&(
            "training-opportunity-v1",
            POLICY,
            doc.source_identity()?,
            self.account.to_lowercase(),
            player_color(doc, &self.account),
            &self.profile,
            best.point,
            last_played,
        ))?);
        Ok(Some(Candidate { index, group }))
    }
}
