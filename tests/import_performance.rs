use katastro::{Document, Review};
use std::{hint::black_box, path::PathBuf, time::Instant};

// Explicit local benchmark, never a timing assertion in the routine test suite.
#[test]
#[ignore = "Requires KATASTRO_SGF_DIR; optional KATASTRO_PERF_RECORD or KATASTRO_PERF_BASELINE"]
fn import_and_position_preparation_measurements() {
    let directory = PathBuf::from(std::env::var_os("KATASTRO_SGF_DIR").expect("KATASTRO_SGF_DIR"));
    let mut games: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sgf")))
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    games.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!games.is_empty());
    let mut imports = Vec::new();
    let mut preparation = Vec::new();
    let mut positions = 0;
    for _ in 0..3 {
        let start = Instant::now();
        let docs: Vec<_> = games
            .iter()
            .map(|(_, bytes)| Document::parse(bytes).unwrap())
            .collect();
        imports.push(start.elapsed().as_secs_f64());
        positions = docs.iter().map(|d| d.nodes.len()).sum::<usize>();
        let start = Instant::now();
        for doc in &docs {
            for id in 0..doc.nodes.len() {
                let _ = black_box(doc.position(id));
            }
        }
        preparation.push(start.elapsed().as_secs_f64());
    }
    // Also exercise public import commands with SQLite and final-board selection.
    let temp = tempfile::TempDir::new().unwrap();
    let mut review = Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    for (path, _) in &games {
        review.import(path).unwrap();
        let last = *review.document().unwrap().mainline.last().unwrap();
        review.select(last).unwrap();
        assert!(review.document().unwrap().board(last).is_ok());
    }
    imports.sort_by(f64::total_cmp);
    preparation.sort_by(f64::total_cmp);
    let measured = serde_json::json!({
        "games":games.len(), "positions":positions,
        "corpus":katastro::digest(&serde_json::to_vec(&games.iter().map(|(_, b)| katastro::digest(b)).collect::<Vec<_>>()).unwrap()),
        "import_seconds":imports[1], "position_seconds":preparation[1],
    });
    println!("{measured}");
    if let Some(path) = std::env::var_os("KATASTRO_PERF_RECORD") {
        std::fs::write(path, measured.to_string()).unwrap();
    }
    if let Some(path) = std::env::var_os("KATASTRO_PERF_BASELINE") {
        let baseline: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(measured["corpus"], baseline["corpus"]);
        for metric in ["import_seconds", "position_seconds"] {
            assert!(
                measured[metric].as_f64().unwrap() < baseline[metric].as_f64().unwrap() * 0.75,
                "{metric} must improve by at least 25%: baseline={}, measured={}",
                baseline[metric],
                measured[metric]
            );
        }
    }
}

/// Repeated work over fully cached games: one Games statistics sweep, reopening each
/// review, planning the first engine request of a new analysis, and the background
/// library pass (preview, screening and training discovery) that follows every launch.
#[test]
#[ignore = "Requires KATASTRO_SGF_DIR; prints medians without asserting elapsed time"]
fn cached_library_measurements() {
    use katastro::{
        Analysis, EngineProfile,
        archive::{Game, categories},
        scheduler::Scheduler,
        training::{Phase, Trainer},
    };
    const SAMPLE: usize = 100;
    let directory = PathBuf::from(std::env::var_os("KATASTRO_SGF_DIR").expect("KATASTRO_SGF_DIR"));
    let mut games: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sgf")))
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            let doc = Document::parse(&bytes).ok()?;
            let root = &doc.nodes[0];
            let game = Game {
                id: String::new(),
                date: String::new(),
                timestamp: None,
                white: root.property("PW")?.into(),
                black: root.property("PB")?.into(),
                result: root.property("RE")?.into(),
                path,
            };
            Some((katastro::digest(&bytes), game, doc))
        })
        .collect();
    games.sort_by(|a, b| a.0.cmp(&b.0));
    games.dedup_by(|a, b| a.0 == b.0);
    games.truncate(SAMPLE);
    assert!(!games.is_empty());
    let profile = EngineProfile {
        model_sha256: "model".into(),
        engine_sha256: "engine".into(),
        settings_digest: "settings".into(),
    };
    let value = Analysis {
        visits: 64,
        winrate: 0.5,
        score_lead: 0.0,
        suggestions: vec![],
        ownership: vec![],
        ownership_visits: 0,
    };
    let temp = tempfile::TempDir::new().unwrap();
    let (reviews, cache) = (temp.path().join("reviews"), temp.path().join("cache"));
    let mut review = Review::new(&reviews, &cache).unwrap();
    for (_, game, doc) in &games {
        review.import(&game.path).unwrap();
        for id in 0..doc.nodes.len() {
            if let Ok(key) = review.analysis_key(id, &profile) {
                review.store_analysis(&key, &value).unwrap();
            }
        }
    }
    let mut trainer =
        Trainer::new(&reviews, &cache, &temp.path().join("out"), profile.clone()).unwrap();
    let database = rusqlite::Connection::open(&cache).unwrap();
    let (mut sweeps, mut reopens, mut plans) = (Vec::new(), Vec::new(), Vec::new());
    let mut passes = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        for (_, game, _) in &games {
            black_box(categories::evidence(&review, game, &game.black, Some(&profile)).unwrap());
        }
        sweeps.push(start.elapsed().as_secs_f64());
        let mut reopen = 0.0;
        for (_, game, _) in &games {
            review.import(&game.path).unwrap();
            let start = Instant::now();
            black_box(review.cached_analysis(&profile).unwrap());
            reopen += start.elapsed().as_secs_f64();
        }
        reopens.push(reopen);
        let start = Instant::now();
        for (_, _, doc) in &games {
            let mut scheduler = Scheduler::new(1, doc.clone(), profile.clone(), Default::default());
            scheduler.unsupported();
            black_box(scheduler.next_request().unwrap());
        }
        plans.push(start.elapsed().as_secs_f64());
        database.execute("DELETE FROM training_games", []).unwrap();
        let start = Instant::now();
        for (_, game, _) in &games {
            trainer.preview_game(&game.path).unwrap();
            assert_eq!(trainer.snapshot().phase, Phase::Idle);
            trainer.screen_game(&game.path).unwrap();
            assert_eq!(trainer.snapshot().phase, Phase::Idle);
            trainer
                .prepare(vec![game.path.clone()], game.black.clone(), false)
                .unwrap();
            assert_eq!(trainer.snapshot().phase, Phase::Idle);
        }
        passes.push(start.elapsed().as_secs_f64());
    }
    let median = |samples: &mut Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        samples[samples.len() / 2] * 1000.0 / games.len() as f64
    };
    println!(
        "games={} positions={} per game: sweep={:.3} ms reopen={:.3} ms first-request={:.3} ms library-pass={:.3} ms",
        games.len(),
        games.iter().map(|(_, _, d)| d.nodes.len()).sum::<usize>(),
        median(&mut sweeps),
        median(&mut reopens),
        median(&mut plans),
        median(&mut passes),
    );
}
