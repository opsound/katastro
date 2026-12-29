//! Leaving the app rests the engine after a while, and returning picks the work up again.
use katastro::worker::{Client, Command, Snapshot};
use serde_json::Value;
use std::{
    io::{BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[path = "support/controlled_engine.rs"]
mod controlled_engine;
use controlled_engine::{config, connection, query};
#[path = "support/training.rs"]
mod support;

fn until(c: &Client, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let s = c
            .recv(deadline.saturating_duration_since(Instant::now()))
            .expect("the worker never reached the expected state");
        assert!(s.error.is_none(), "{:?}", s.error);
        if done(&s) {
            return s;
        }
    }
}
/// The user switched to another app this long ago.
fn left(c: &Client, minutes: u64) {
    let since = Instant::now().checked_sub(Duration::from_secs(minutes * 60));
    c.send(Command::Away(since)).unwrap();
}
fn returned(c: &Client) {
    c.send(Command::Away(None)).unwrap();
}
/// The state once the worker has acted on every earlier command.
fn settled(c: &Client) -> Snapshot {
    c.send(Command::SetSoundMuted(true)).unwrap();
    until(c, |s| s.sound_muted);
    c.send(Command::SetSoundMuted(false)).unwrap();
    until(c, |s| !s.sound_muted)
}
fn answer(engine: &mut BufReader<TcpStream>, q: &Value) {
    for turn in q["analyzeTurns"].as_array().unwrap() {
        let mut reply = support::reply(q, false, true);
        reply["turnNumber"] = turn.clone();
        writeln!(engine.get_mut(), "{reply}").unwrap();
    }
}
fn until_terminated(engine: &mut BufReader<TcpStream>) {
    while query(engine)["action"] != "terminate_all" {}
}
fn game(root: &Path, name: &str, komi: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::write(&path, format!("(;SZ[9]KM[{komi}];B[bb];W[cc])")).unwrap();
    path
}

// Benefit: a review left open behind other apps stops using the GPU, and is
// running again when the user returns, on the same engine and with its chart.
// Regressions could stop too early, never stop, lose estimates, or stay paused.
#[test]
fn a_review_rests_once_the_user_has_been_away_and_continues_on_return() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let c = Client::spawn(
        root.join("reviews"),
        root.join("cache"),
        config(root, &listener),
    );
    c.send(Command::OpenAndAnalyze(game(root, "game.sgf", "6.5")))
        .unwrap();
    let mut engine = connection(&listener);
    let coverage = query(&mut engine);

    left(&c, 9);
    assert!(settled(&c).running, "stopped before the time was up");
    answer(&mut engine, &coverage);
    until(&c, |s| s.coverage == (3, 3));

    left(&c, 10);
    let resting = until(&c, |s| !s.running);
    until_terminated(&mut engine);
    assert!(resting.status.contains("away"), "{}", resting.status);
    // Looking around meanwhile must not wake the engine.
    c.send(Command::Last).unwrap();
    assert!(!settled(&c).running);

    returned(&c);
    let back = until(&c, |s| s.running);
    assert_eq!(back.coverage, (3, 3), "the chart was lost");
    let next = query(&mut engine);
    assert!(next["maxVisits"].as_u64().unwrap() > 1, "{next}");
}

// Benefit: leaving and returning never overrides an explicit Pause, whether it
// was chosen before leaving or while the review was already resting.
#[test]
fn returning_does_not_resume_a_review_the_user_paused() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let c = Client::spawn(
        root.join("reviews"),
        root.join("cache"),
        config(root, &listener),
    );
    c.send(Command::OpenAndAnalyze(game(root, "game.sgf", "6.5")))
        .unwrap();
    until(&c, |s| s.running);
    c.send(Command::Pause).unwrap();
    let paused = until(&c, |s| !s.running);
    left(&c, 10);
    assert_eq!(settled(&c).status, paused.status);
    returned(&c);
    assert!(!settled(&c).running);

    c.send(Command::Start).unwrap();
    until(&c, |s| s.running);
    left(&c, 10);
    until(&c, |s| !s.running);
    c.send(Command::Pause).unwrap();
    returned(&c);
    assert!(!settled(&c).running);
}

// Benefit: screening a large library also rests, including when a scheduled sync
// brings new games meanwhile. On return it covers the refreshed library.
#[test]
fn library_analysis_rests_through_a_sync_and_continues_on_return() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = config(root, &listener);
    config.analysis.parallel_positions = 1;
    let c = Client::spawn(root.join("reviews"), root.join("cache"), config);
    let library = |games| Command::PrepareTrainingLibraries(vec![("me".into(), games)]);
    let old = game(root, "old.sgf", "6.5");
    c.send(library(vec![old.clone()])).unwrap();
    until(&c, |s| s.preparing_training);
    let mut engine = connection(&listener);
    assert_eq!(query(&mut engine)["komi"], 6.5);

    left(&c, 10);
    let resting = until(&c, |s| !s.preparing_training);
    assert_eq!(query(&mut engine)["action"], "terminate_all");
    assert!(resting.status.contains("away"), "{}", resting.status);
    returned(&c);
    until(&c, |s| s.preparing_training);
    assert_eq!(query(&mut engine)["komi"], 6.5);

    left(&c, 10);
    until(&c, |s| !s.preparing_training);
    assert_eq!(query(&mut engine)["action"], "terminate_all");
    c.send(library(vec![game(root, "new.sgf", "7.5"), old]))
        .unwrap();
    assert!(
        !settled(&c).preparing_training,
        "a sync woke the engine while the user was away"
    );

    returned(&c);
    until(&c, |s| s.preparing_training);
    assert_eq!(query(&mut engine)["komi"], 7.5);
}

// Benefit: dropping a game on the visible window from another app still analyzes
// it, even though the window has been in the background for a long time.
#[test]
fn opening_a_game_while_away_restarts_the_countdown() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let c = Client::spawn(
        root.join("reviews"),
        root.join("cache"),
        config(root, &listener),
    );
    left(&c, 60);
    c.send(Command::OpenAndAnalyze(game(root, "game.sgf", "6.5")))
        .unwrap();
    until(&c, |s| s.running);
    assert!(settled(&c).running, "the dropped game was not analyzed");
    let mut engine = connection(&listener);
    assert_eq!(query(&mut engine)["komi"], 6.5);
}

// Benefit: someone who leaves deep analysis running overnight can turn this off.
#[test]
fn analysis_continues_while_away_when_the_setting_is_off() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = config(root, &listener);
    config.analysis.away_minutes = None;
    let c = Client::spawn(root.join("reviews"), root.join("cache"), config);
    c.send(Command::OpenAndAnalyze(game(root, "game.sgf", "6.5")))
        .unwrap();
    until(&c, |s| s.running);
    left(&c, 600);
    assert!(settled(&c).running);
}

// Benefit: an error is still there after switching to Finder to fix its cause.
#[test]
fn switching_apps_keeps_an_error_on_screen() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let c = Client::spawn(root.join("reviews"), root.join("cache"), Default::default());
    c.send(Command::Open(root.join("missing.sgf"))).unwrap();
    while c.recv(Duration::from_secs(5)).unwrap().error.is_none() {}
    for since in [Some(Instant::now()), None] {
        c.send(Command::Away(since)).unwrap();
        assert!(c.recv(Duration::from_secs(5)).unwrap().error.is_some());
    }
}
