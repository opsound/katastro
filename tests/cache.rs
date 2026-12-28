use katastro::{Analysis, EngineProfile, Point, Review, scheduler::Scheduler};
use std::fs;
use tempfile::TempDir;
fn profile() -> EngineProfile {
    EngineProfile {
        model: "model-a".into(),
        engine: "engine-a".into(),
        settings: "black-perspective-v1".into(),
    }
}
fn sample(visits: u64) -> Analysis {
    Analysis {
        ownership: vec![],
        ownership_visits: 0,
        visits,
        winrate: 0.0,
        score_lead: 0.0,
        suggestions: vec![],
    }
}

#[test]
fn preview_scores_keep_the_strongest_compatible_result_until_cache_eviction() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, "(;SZ[9];B[dd])").unwrap();
    let mut review = Review::new(&temp.path().join("review"), &temp.path().join("cache")).unwrap();
    review.import(&source).unwrap();
    let key = review.analysis_key(1, &profile()).unwrap();
    for (visits, score_lead, expected) in
        [(7, 3.0, None), (16, 9.0, Some(9.0)), (8, 2.0, Some(9.0))]
    {
        review
            .store_library_preview(
                &key,
                &Analysis {
                    score_lead,
                    ..sample(visits)
                },
            )
            .unwrap();
        assert_eq!(
            review.library_score(&key).unwrap().map(|(score, _)| score),
            expected
        );
    }
    assert!(review.cached_analysis(&profile()).unwrap().is_empty());
    review.clear_analysis().unwrap();
    assert_eq!(review.library_score(&key).unwrap(), None);
}

#[test]
fn root_setup_and_root_move_keep_distinct_analysis_histories_and_cached_results() {
    use katastro::{Document, scheduler::Scheduler};
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("root-move.sgf");
    fs::write(&source, "(;SZ[9]HA[2]AB[cc][gg]AW[dc]PL[W]W[ee];B[ff])").unwrap();
    let mut app = Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    app.import(&source).unwrap();
    let doc = app.document().unwrap().clone();
    let pos = doc.position(0).unwrap();
    assert_eq!(pos.initial_player, "W");
    assert_eq!(
        pos.initial_stones,
        vec![
            ("B".into(), "C7".into()),
            ("W".into(), "D7".into()),
            ("B".into(), "G3".into())
        ]
    );
    assert_eq!(pos.moves, vec![("W".into(), "E5".into())]);
    let split = Document::parse(b"(;SZ[9]HA[2]AB[cc][gg]AW[dc]PL[W];W[ee];B[ff])").unwrap();
    assert_eq!(doc.position(1).unwrap(), split.position(2).unwrap());
    let mut scheduler = Scheduler::new(1, doc, profile(), Default::default());
    let request = scheduler.next_request().unwrap().unwrap();
    assert_eq!(request.query["analyzeTurns"], serde_json::json!([1, 2]));
    for (turn, targets) in request.targets {
        for target in targets {
            assert_eq!(
                target.key,
                app.analysis_key(target.node, &profile()).unwrap()
            );
            let mut value = sample(64);
            value.score_lead = turn as f64;
            app.store_analysis(&target.key, &value).unwrap();
        }
    }
    drop(app);
    let mut reopened =
        Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    reopened.import(&source).unwrap();
    let cached = reopened.cached_analysis(&profile()).unwrap();
    assert_eq!(cached[&0].score_lead, 1.0);
    assert_eq!(cached[&1].score_lead, 2.0);
}
#[test]
fn reopen_restores_partial_analysis_and_deeper_results_without_an_engine() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, "(;SZ[9];B[cc];W[gg])").unwrap();
    let mut app = Review::new(
        &temp.path().join("review.sqlite"),
        &temp.path().join("cache.sqlite"),
    )
    .unwrap();
    app.import(&source).unwrap();
    let line = app.document().unwrap().mainline.clone();
    let key = app.analysis_key(line[1], &profile()).unwrap();
    app.store_analysis(&key, &sample(64)).unwrap();
    app.store_analysis(&key, &sample(1)).unwrap();
    assert!(
        app.store_analysis(
            &key,
            &Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits: 5,
                winrate: f64::NAN,
                score_lead: 3.0,
                suggestions: vec![],
            }
        )
        .is_err()
    );
    drop(app);
    let mut app = Review::new(
        &temp.path().join("review.sqlite"),
        &temp.path().join("cache.sqlite"),
    )
    .unwrap();
    let renamed = temp.path().join("renamed.sgf");
    fs::rename(&source, &renamed).unwrap();
    app.import(&renamed).unwrap();
    let results = app.cached_analysis(&profile()).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[&line[1]], sample(64));
    assert!(!results.contains_key(&line[0]));
    let mut changed = profile();
    changed.model = "other-model".into();
    assert!(app.cached_analysis(&changed).unwrap().is_empty());
    changed = profile();
    changed.engine = "other-engine".into();
    assert!(app.cached_analysis(&changed).unwrap().is_empty());
    changed = profile();
    changed.settings = "other-settings".into();
    assert!(app.cached_analysis(&changed).unwrap().is_empty());
}
#[test]
fn cache_identity_distinguishes_history_rules_komi_setup_side_and_size() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    let mut app = Review::new(
        &temp.path().join("review.sqlite"),
        &temp.path().join("cache.sqlite"),
    )
    .unwrap();
    let cases = [
        "(;SZ[9]KM[7.5]RU[Chinese];B[cc];W[gg])",
        "(;SZ[9]KM[6.5]RU[Chinese];B[cc];W[gg])",
        "(;SZ[9]KM[7.5]RU[Japanese];B[cc];W[gg])",
        "(;SZ[9]KM[7.5]RU[Chinese]AB[aa];B[cc];W[gg])",
        "(;SZ[9]KM[7.5]RU[Chinese]PL[W];W[gg];B[cc])",
        "(;SZ[13]KM[7.5]RU[Chinese];B[cc];W[gg])",
        "(;SZ[9]KM[7.5]RU[Chinese];B[cc];W[];B[];W[gg])",
    ];
    let mut keys = std::collections::HashSet::new();
    for sgf in cases {
        fs::write(&source, sgf).unwrap();
        app.import(&source).unwrap();
        let last = *app.document().unwrap().mainline.last().unwrap();
        assert!(keys.insert(app.analysis_key(last, &profile()).unwrap()));
    }
}
#[test]
fn clearing_analysis_does_not_erase_variations_and_comments_do_not_change_analysis_identity() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, "(;SZ[9];B[cc])").unwrap();
    let mut app = Review::new(
        &temp.path().join("review.sqlite"),
        &temp.path().join("cache.sqlite"),
    )
    .unwrap();
    app.import(&source).unwrap();
    let key = app.analysis_key(1, &profile()).unwrap();
    app.store_analysis(&key, &sample(64)).unwrap();
    assert_eq!(app.cached_analysis(&profile()).unwrap().len(), 1);
    app.select(1).unwrap();
    app.play(Some(Point::new(3, 3))).unwrap();
    app.clear_analysis().unwrap();
    drop(app);
    let mut app = Review::new(
        &temp.path().join("review.sqlite"),
        &temp.path().join("cache.sqlite"),
    )
    .unwrap();
    app.import(&source).unwrap();
    assert_eq!(app.document().unwrap().nodes.len(), 3);
    assert!(app.cached_analysis(&profile()).unwrap().is_empty());
    fs::write(&source, "(;SZ[9]C[a new comment];B[cc]C[another])").unwrap();
    app.import(&source).unwrap();
    assert_eq!(app.analysis_key(1, &profile()).unwrap(), key);
    assert_eq!(
        app.document().unwrap().nodes.len(),
        3,
        "metadata edits must not discard saved variations"
    );
}

#[test]
fn cheap_results_are_transient_and_only_deepest_eligible_results_are_saved() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, "(;SZ[9];B[cc];W[gg])").unwrap();
    let reviews = temp.path().join("reviews");
    let cache = temp.path().join("cache");
    let mut app = Review::new(&reviews, &cache).unwrap();
    app.import(&source).unwrap();
    for visits in [1, 8] {
        let key = app.analysis_key(0, &profile()).unwrap();
        app.store_analysis(&key, &sample(visits)).unwrap();
        assert!(
            app.cached_analysis(&profile()).unwrap().is_empty(),
            "cheap estimates leaked to disk"
        );
    }
    let key = app.analysis_key(1, &profile()).unwrap();
    for visits in [64, 1024, 256, 64] {
        app.store_analysis(&key, &sample(visits)).unwrap();
    }
    app.select(1).unwrap();
    let branch = app.play(Some(Point::new(3, 3))).unwrap();
    drop(app);
    let mut reopened = Review::new(&reviews, &cache).unwrap();
    reopened.import(&source).unwrap();
    assert_eq!(reopened.document().unwrap().selected, branch);
    assert_eq!(
        reopened.cached_analysis(&profile()).unwrap()[&1].visits,
        1024
    );
    let conn = rusqlite::Connection::open(&cache).unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM analysis", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn chart_and_group_maps_keep_their_deepest_completed_depths_independently() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, b"(;SZ[9];B[bb])").unwrap();
    let mut app = Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    app.import(&source).unwrap();
    let key = app.analysis_key(1, &profile()).unwrap();
    app.store_analysis(&key, &sample(16384)).unwrap();
    let mut transient_on_deep_chart = sample(16384);
    transient_on_deep_chart.ownership = vec![0.7; 81];
    transient_on_deep_chart.ownership_visits = 1;
    app.store_analysis(&key, &transient_on_deep_chart).unwrap();
    assert!(
        app.cached_analysis(&profile()).unwrap()[&1]
            .ownership
            .is_empty(),
        "a cheap preview carried with a deep chart must stay off disk"
    );
    let mut map = sample(64);
    map.ownership = vec![0.9; 81];
    map.ownership_visits = 64;
    app.store_analysis(&key, &map).unwrap();
    let cached = app.cached_analysis(&profile()).unwrap();
    assert_eq!(cached[&1].visits, 16384);
    assert_eq!(
        cached[&1].ownership_depth(),
        64,
        "a completed map must fill in missing ownership without replacing the chart"
    );
    map.visits = 256;
    map.ownership_visits = 256;
    map.ownership.fill(-0.9);
    app.store_analysis(&key, &map).unwrap();
    map.visits = 64;
    map.ownership_visits = 64;
    map.ownership.fill(0.0);
    app.store_analysis(&key, &map).unwrap();
    app.store_analysis(&key, &sample(65536)).unwrap();
    let mut quick_on_deep_chart = sample(65536);
    quick_on_deep_chart.ownership = vec![0.5; 81];
    quick_on_deep_chart.ownership_visits = 1;
    app.store_analysis(&key, &quick_on_deep_chart).unwrap();
    drop(app);
    let mut reopened =
        Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    reopened.import(&source).unwrap();
    let stored = reopened.cached_analysis(&profile()).unwrap();
    assert_eq!(stored[&1].visits, 65536);
    assert_eq!(stored[&1].ownership_depth(), 256);
    assert_eq!(
        stored[&1].ownership,
        vec![-0.9; 81],
        "late cheap maps and deep replies without ownership must preserve the best complete map"
    );
}

/// The analysis cache can always be rebuilt, so one unreadable row must cost a
/// recalculation of that position instead of the whole game's analysis.
#[test]
fn an_unreadable_cached_result_is_recalculated_without_losing_the_rest_of_the_chart() {
    for damage in [
        "{\"visits\":",
        "{}",
        r#"{"visits":1024,"winrate":7.0,"score_lead":0.0,"suggestions":[],"ownership":[],"ownership_visits":0}"#,
    ] {
        let temp = TempDir::new().unwrap();
        let source = temp.path().join("game.sgf");
        fs::write(&source, "(;SZ[9];B[cc];W[gg])").unwrap();
        let cache = temp.path().join("cache");
        let mut app = Review::new(&temp.path().join("reviews"), &cache).unwrap();
        app.import(&source).unwrap();
        app.select(1).unwrap();
        let keys: Vec<_> = (0..3)
            .map(|node| app.analysis_key(node, &profile()).unwrap())
            .collect();
        for key in &keys {
            app.store_analysis(key, &sample(1024)).unwrap();
        }
        rusqlite::Connection::open(&cache)
            .unwrap()
            .execute(
                "UPDATE analysis SET result=?1 WHERE key=?2",
                rusqlite::params![damage, keys[1]],
            )
            .unwrap();
        let chart = app.cached_analysis(&profile()).expect(damage);
        assert_eq!(chart.keys().copied().collect::<Vec<_>>(), [0, 2]);
        let mut scheduler = Scheduler::new(1, app.document().unwrap().clone(), profile(), chart);
        let request = scheduler.next_request().unwrap().unwrap();
        assert_eq!(request.query["analyzeTurns"], serde_json::json!([1]));
        app.store_analysis(&keys[1], &sample(64)).unwrap();
        assert_eq!(
            app.cached_analysis(&profile()).unwrap()[&1].visits,
            64,
            "the unreadable row's recorded depth must not block its replacement"
        );
    }
}

/// An older release's analysis is recalculated, never misread, and reviews survive it.
#[test]
fn an_older_analysis_cache_is_replaced_without_touching_saved_variations() {
    let temp = TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    fs::write(&source, "(;SZ[9];B[cc];W[gg])").unwrap();
    let (reviews, cache) = (temp.path().join("reviews"), temp.path().join("cache"));
    let mut app = Review::new(&reviews, &cache).unwrap();
    app.import(&source).unwrap();
    app.select(1).unwrap();
    let branch = app.play(Some(Point::new(3, 3))).unwrap();
    drop(app);
    fs::remove_file(&cache).unwrap();
    let old = rusqlite::Connection::open(&cache).unwrap();
    old.execute_batch(
        "CREATE TABLE analysis (key TEXT PRIMARY KEY, visits INTEGER NOT NULL, result TEXT NOT NULL);
         CREATE TABLE library_previews (key TEXT PRIMARY KEY, visits INTEGER NOT NULL, score_lead REAL NOT NULL);
         CREATE TABLE training_games (key TEXT PRIMARY KEY, result TEXT NOT NULL);
         INSERT INTO analysis VALUES ('old', 1024, '{}');",
    )
    .unwrap();
    drop(old);
    let mut app = Review::new(&reviews, &cache).unwrap();
    app.import(&source).unwrap();
    assert_eq!(app.document().unwrap().selected, branch);
    assert!(app.cached_analysis(&profile()).unwrap().is_empty());
    let key = app.analysis_key(branch, &profile()).unwrap();
    app.store_analysis(&key, &sample(256)).unwrap();
    drop(app);
    // The current version's results stay, and the old ones take no space.
    let mut app = Review::new(&reviews, &cache).unwrap();
    app.import(&source).unwrap();
    assert_eq!(
        app.cached_analysis(&profile()).unwrap()[&branch].visits,
        256
    );
    let rows: i64 = rusqlite::Connection::open(&cache)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM analysis", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

/// Hours of analysis are found again only while the same files and moves always produce
/// the same key. After an intended change, raise the cache version and update these.
#[test]
fn analysis_keys_are_reproducible_and_follow_the_model_and_engine_contents() {
    use katastro::engine::{Engine, EngineConfig};
    let temp = TempDir::new().unwrap();
    let config = EngineConfig {
        model: temp.path().join("model"),
        executable: temp.path().join("engine"),
        analysis: Default::default(),
    };
    let source = temp.path().join("game.sgf");
    fs::write(&source, b"(;SZ[9]KM[6.5]RU[Japanese];B[aa];W[])").unwrap();
    let mut app = Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    app.import(&source).unwrap();
    let key = |model: &[u8], engine: &[u8]| {
        fs::write(&config.model, model).unwrap();
        fs::write(&config.executable, engine).unwrap();
        app.analysis_key(2, &Engine::profile(&config).unwrap())
            .unwrap()
            .to_string()
    };
    // Larger than one read, so every part of a model file counts.
    let mut model = vec![17; (1 << 20) + 7];
    let original = key(&model, b"engine");
    assert_eq!(original, "ee35690ea8045c22c6346fce1662d39a");
    model[1 << 20] ^= 1;
    assert_ne!(key(&model, b"engine"), original);
    model[1 << 20] ^= 1;
    assert_ne!(key(&model, b"newer engine"), original);
    assert_eq!(key(&model, b"engine"), original);
}
