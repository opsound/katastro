#![cfg(feature = "desktop")]
use eframe::egui::vec2;
use egui_kittest::{Harness, kittest::Queryable};
use katastro::{
    Color, Point, Review,
    engine::EngineConfig,
    ui,
    worker::{Command, Snapshot},
};
use std::path::Path;
#[path = "support/review_ui.rs"]
mod review_ui;
use katastro::worker::Client;
use review_ui::{WorkerUi, until};
struct State {
    review: Review,
    snapshot: Snapshot,
}
fn state(root: &Path) -> State {
    imported_state(root, "(;SZ[9];B[cc];W[gg];B[cg])")
}
fn imported_state(root: &Path, sgf: &str) -> State {
    let source = root.join("game.sgf");
    std::fs::write(&source, sgf).unwrap();
    let mut review = Review::new(&root.join("reviews"), &root.join("cache")).unwrap();
    review.import(&source).unwrap();
    let mut state = State {
        review,
        snapshot: Snapshot::empty(EngineConfig::default()),
    };
    state.sync();
    state
}
impl State {
    fn harness(self, size: eframe::egui::Vec2) -> Harness<'static, State> {
        Harness::builder()
            .with_size(size)
            .build_ui_state(|ui, state: &mut State| state.render(ui), self)
    }

    fn sync(&mut self) {
        self.snapshot.source = self.review.source().map(Path::to_path_buf);
        self.snapshot.document = self.review.document().cloned();
        self.snapshot.board = self.review.document().map(|d| d.board(d.selected).unwrap());
    }
    fn render(&mut self, ui: &mut eframe::egui::Ui) {
        ui.ctx().global_style_mut(|style| {
            style.spacing.item_spacing = eframe::egui::vec2(10.0, 8.0);
            style.spacing.button_padding = eframe::egui::vec2(12.0, 7.0);
        });
        for action in ui::render(ui, &self.snapshot) {
            let ui::Action::Review(command) = action else {
                continue;
            };
            match command {
                Command::Play(point) => {
                    self.review.play(point).unwrap();
                }
                Command::Select(id) => {
                    self.review.select(id).unwrap();
                }
                Command::First => {
                    self.review.select(0).unwrap();
                }
                Command::Step(false) => {
                    let parent = self.review.document().unwrap().nodes
                        [self.review.document().unwrap().selected]
                        .parent;
                    if let Some(id) = parent {
                        self.review.select(id).unwrap();
                    }
                }
                Command::Step(true) => {
                    let doc = self.review.document().unwrap();
                    let child = doc.continuation(doc.selected);
                    if let Some(id) = child {
                        self.review.select(id).unwrap();
                    }
                }
                _ => {}
            }
        }
        self.sync();
    }
}
#[test]
fn variations_header_shows_the_current_move_and_navigation_on_one_row() {
    use eframe::egui::pos2;
    use egui_kittest::kittest::NodeT;

    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[9];B[cc];C[diagram];W[gg];B[cg])");
    state.review.select(2).unwrap();
    state.sync();
    let mut h = state.harness(vec2(900.0, 680.0));
    let viewport = h.get_by_label("Timeline viewport").rect();
    let divider = pos2(viewport.left() - 14.0, viewport.center().y);
    let narrow = divider + vec2(100.0, 0.0);
    h.hover_at(divider);
    h.run_steps(2);
    h.drag_at(divider);
    h.step();
    h.hover_at(narrow);
    h.step();
    h.drop_at(narrow);
    h.run();
    let viewport = h.get_by_label("Timeline viewport").rect();
    assert!(
        viewport.width() <= 302.0,
        "expected the minimum sidebar width: {viewport:?}"
    );
    let heading = h.get_by_label("VARIATIONS").rect();
    let controls = [
        heading,
        h.get_by_label("Move 1").rect(),
        h.get_by_label("Previous move").rect(),
        h.get_by_label("Next move").rect(),
        h.get_by_label("More move actions").rect(),
    ];
    for (i, control) in controls.iter().enumerate() {
        assert!(control.bottom() <= viewport.top());
        assert!(
            control.left() >= viewport.left() - 1.0 && control.right() <= viewport.right() + 1.0,
            "header control clipped at the minimum sidebar width: {control:?} {viewport:?}"
        );
        assert!(
            controls[i + 1..]
                .iter()
                .all(|other| !control.intersects(*other))
        );
    }
    assert!(
        controls[1..]
            .iter()
            .all(|control| (heading.center().y - control.center().y).abs() <= 4.0),
        "navigation and move number must stay on the same row as Variations"
    );
    let header_bottom = controls
        .iter()
        .map(|r| r.bottom())
        .fold(heading.bottom(), f32::max);
    assert!(
        viewport.top() - header_bottom <= 12.0,
        "the tree loses space below its header"
    );
    for (name, glyph, direction) in [("Previous move", "‹", -1.0_f32), ("Next move", "›", 1.0)]
    {
        let bounds = h.get_by_label(name).rect();
        if painted_text_in(&h, bounds).iter().any(|text| text == glyph) {
            continue;
        }
        let ink_center = |dy| {
            let dots: Vec<_> = (-8..=8)
                .filter(|dx| tree_edge_at(&h, bounds.center() + vec2(*dx as f32, dy)).is_some())
                .collect();
            assert!(
                !dots.is_empty(),
                "{name} has no visible chevron at row {dy}"
            );
            (dots[0] + dots[dots.len() - 1]) as f32 / 2.0
        };
        let tip = ink_center(0.0);
        for y in [-3.0, 3.0] {
            assert!(
                (tip - ink_center(y)) * direction > 1.0,
                "{name} points the wrong way"
            );
        }
    }
    let more = h.get_by_label("More move actions").rect();
    let font_ellipsis = painted_text_in(&h, more).iter().any(|text| {
        ["…", "⋯", "..."].contains(&text.as_str())
            && h.ctx.fonts_mut(|fonts| {
                fonts.has_glyphs(&eframe::egui::FontId::proportional(16.0), text)
            })
    });
    let dot_centers: Vec<_> = h
        .output()
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            eframe::egui::Shape::Circle(c) if more.contains(c.center) && c.fill.a() > 0 => {
                Some(c.center)
            }
            _ => None,
        })
        .collect();
    let drawn_ellipsis = dot_centers.len() == 3
        && dot_centers
            .windows(2)
            .all(|p| (p[0].y - p[1].y).abs() < 1.0 && (p[0].x - p[1].x).abs() > 2.0);
    assert!(
        font_ellipsis || drawn_ellipsis,
        "More has no visible three-dot icon in the current font"
    );
    assert!(viewport.contains_rect(h.get_by_label("Tree node 2").rect()));
    assert!(h.query_by_label("Played game on top").is_none());
    assert_eq!(h.state().review.document().unwrap().selected, 2);
    h.get_by_label("Previous move").click();
    h.run();
    assert_eq!(h.state().review.document().unwrap().selected, 1);
    h.get_by_label("Move 1");
    h.get_by_label("Next move").click();
    h.run();
    assert_eq!(h.state().review.document().unwrap().selected, 2);
    h.get_by_label("Next move").click();
    h.run();
    h.get_by_label("Move 2");
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(6, 6)),
        Some(Color::White)
    );
    h.get_by_label("Tree node 4").click();
    h.run();
    assert!(h.get_by_label("Next move").accesskit_node().is_disabled());
    h.get_by_label("Tree node 0").click();
    h.run();
    assert!(
        h.get_by_label("Previous move")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn variations_header_menu_navigates_dismisses_and_saves_a_pass_branch() {
    let temp = tempfile::TempDir::new().unwrap();
    let source = temp.path().join("header.sgf");
    std::fs::write(&source, "(;SZ[9](;B[cc];W[gg];B[cg])(;B[dd]))").unwrap();
    let reviews = temp.path().join("reviews");
    let cache = temp.path().join("cache");
    let client = Client::spawn(reviews.clone(), cache.clone(), EngineConfig::default());
    client.send(Command::Open(source.clone())).unwrap();
    client.send(Command::Select(1)).unwrap();
    let snapshot = until(&client, |s| {
        s.document.as_ref().is_some_and(|d| d.selected == 1)
    });
    assert_eq!(
        snapshot.document.as_ref().unwrap().vertical_neighbor(true),
        Some(4)
    );
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(900.0, 680.0))
        .build_ui_state(
            |ui, state: &mut WorkerUi| state.render(ui),
            WorkerUi::new(client, snapshot),
        );
    for action in ["First move", "Last move", "Pass"] {
        assert!(
            h.query_by_label(action).is_none(),
            "{action} crowds the closed header"
        );
    }
    h.get_by_label("More move actions").click();
    h.run();
    for action in ["First move", "Last move", "Pass"] {
        h.get_by_label(action);
    }
    if let Some(path) = std::env::var_os("KATASTRO_MOVE_MENU_PREVIEW") {
        h.remove_cursor();
        h.run();
        h.render().unwrap().save(path).unwrap();
    }
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(
        h.state().commands_sent,
        0,
        "keyboard navigation escaped the open menu"
    );
    h.get_by_label("Move 1");
    h.get_by_label("Pass");
    h.key_press(eframe::egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("Pass").is_none());
    assert_eq!(
        h.state().commands_sent,
        0,
        "dismissing the menu sent a command"
    );
    for (action, node) in [
        ("Last move", 3),
        ("First move", 0),
        ("Next move", 1),
        ("Pass", 5),
    ] {
        if action != "Next move" {
            h.get_by_label("More move actions").click();
            h.run();
        }
        let before = h.state().commands_sent;
        h.get_by_label(action).click();
        h.run();
        assert_eq!(
            h.state().commands_sent,
            before + 1,
            "{action} did not send one review command"
        );
        let updated = until(&h.state().client, |s| {
            s.document.as_ref().is_some_and(|d| d.selected == node)
        });
        h.state_mut().snapshot = updated;
        h.run();
        assert!(
            h.query_by_label("Pass").is_none(),
            "menu stayed open after choosing {action}"
        );
    }
    h.get_by_label("Move 2");
    drop(h);
    let mut reopened = Review::new(&reviews, &cache).unwrap();
    reopened.import(&source).unwrap();
    let doc = reopened.document().unwrap();
    assert_eq!(doc.mainline, vec![0, 1, 2, 3]);
    assert_eq!(doc.selected, 5);
    assert_eq!(doc.nodes[5].parent, Some(1));
    assert_eq!(doc.nodes[5].played.unwrap().color, Color::White);
    assert_eq!(doc.nodes[5].played.unwrap().point, None);
}

#[test]
fn actual_board_and_tree_input_creates_and_selects_persistent_variations() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = state(temp.path()).harness(vec2(1200.0, 820.0));
    h.get_by_label("Next move").click();
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 1);
    h.get_by_label("Play D6").click();
    h.run();
    let branch = h.state().snapshot.document.as_ref().unwrap().selected;
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(3, 3)),
        Some(Color::White)
    );
    assert_eq!(
        h.state().snapshot.document.as_ref().unwrap().mainline.len(),
        4
    );
    h.get_by_label("Previous move").click();
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 1);
    let branch_bounds = h.get_by_label(&format!("Tree node {branch}")).rect();
    let status_bounds = h.get_by_label("Open an SGF to begin").rect();
    assert!(
        branch_bounds.max.y <= status_bounds.min.y - 9.0,
        "the first variation must fit completely above the status bar: {branch_bounds:?} {status_bounds:?}"
    );
    h.get_by_label(&format!("Tree node {branch}")).click();
    h.run();
    assert_eq!(
        h.state().snapshot.document.as_ref().unwrap().selected,
        branch
    );
    drop(h);
    let mut reopened = state(temp.path());
    reopened
        .review
        .import(&temp.path().join("game.sgf"))
        .unwrap();
    assert_eq!(reopened.review.document().unwrap().nodes.len(), 5);
}
#[test]
fn height_filling_board_keeps_review_controls_in_the_sidebar_and_branches_usable() {
    use eframe::egui::{Rect, Vec2, pos2, vec2};

    for window in [vec2(1600.0, 900.0), vec2(1200.0, 860.0), vec2(900.0, 680.0)] {
        let temp = tempfile::TempDir::new().unwrap();
        let mut h = Harness::builder().with_size(window).build_ui_state(
            |ui, state: &mut State| state.render(ui),
            imported_state(temp.path(), "(;SZ[9]PB[Alice]PW[Bob];B[cc];W[gg];B[cg])"),
        );
        let board = h.get_by_label("Go board").rect();
        let analysis_heading = h.get_by_label("Game analysis").rect();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), window);
        let games = h.get_by_label("Games").rect();
        for label in ["Training", "Play AI"] {
            let destination = h.get_by_label(label).rect();
            assert!(
                destination.y_range().contains(games.center().y)
                    && screen.contains_rect(destination),
                "{label} should be visible in the Games navigation row: {games:?} {destination:?}"
            );
        }
        assert!(games.bottom() <= h.get_by_label("Open SGF").rect().top());
        let controls = [
            "Black player: Alice",
            "White player: Bob",
            "AI moves",
            "Group strength",
            "Open SGF",
            "Export SGF",
            "Engine settings",
            "VARIATIONS",
            "Move 0",
            "Previous move",
            "Next move",
            "More move actions",
            "Timeline viewport",
            "Open an SGF to begin",
        ];
        for label in controls {
            let control = h.get_by_label(label).rect();
            assert!(
                control.min.x > board.max.x,
                "{label} steals board space: {board:?} {control:?}"
            );
            assert!(
                screen.contains_rect(control),
                "{label} is outside the {window:?} window: {control:?}"
            );
        }
        if window.x >= 1600.0 {
            assert!(
                board.min.y <= 16.0 && board.max.y >= window.y - 16.0,
                "a header, footer, or controls still reduce the board's height: {board:?}"
            );
        } else {
            let sidebar = h.get_by_label("Timeline viewport").rect();
            assert!(
                board.width() >= (sidebar.min.x - 40.0).min(window.y - 32.0),
                "unused space makes the board smaller than necessary: {board:?} {sidebar:?}"
            );
        }
        assert!(
            (board.width() - board.height()).abs() < 1.0,
            "the board was stretched"
        );

        h.get_by_label("Next move").click();
        h.run();
        assert_eq!(h.state().review.document().unwrap().selected, 1);
        h.get_by_label("Play D6").click();
        h.run();
        let branch = h.state().review.document().unwrap().selected;
        assert_eq!(
            h.state()
                .snapshot
                .board
                .as_ref()
                .unwrap()
                .stone(Point::new(3, 3)),
            Some(Color::White)
        );
        let tree = h.get_by_label("Timeline viewport").rect();
        assert!(
            tree.contains_rect(
                h.get_by_label(&format!("Tree node {branch}"))
                    .rect()
                    .expand(2.0)
            )
        );
        h.get_by_label("Previous move").click();
        h.run();
        h.get_by_label(&format!("Tree node {branch}")).click();
        h.run();
        assert_eq!(h.state().review.document().unwrap().selected, branch);
        h.get_by_label("AI moves").click();
        h.get_by_label("Group strength").click();
        h.run();
        assert_eq!(
            h.get_by_label("Go board").rect(),
            board,
            "sidebar state resized the board"
        );
        for visits in [1, 64] {
            h.state_mut().snapshot.values.insert(
                branch,
                katastro::Analysis {
                    ownership: vec![0.0; 81],
                    ownership_visits: visits,
                    visits: 256,
                    score_lead: 2.5,
                    winrate: 0.6,
                    suggestions: vec![],
                },
            );
            h.run();
            assert_eq!(
                h.get_by_label("Game analysis").rect(),
                analysis_heading,
                "the ownership legend moved the analysis column"
            );
        }
        let error = "An engine error with enough detail to wrap inside the sidebar instead of reserving a footer across the board.";
        h.state_mut().snapshot.error = Some(error.into());
        h.run();
        assert_eq!(
            h.get_by_label("Go board").rect(),
            board,
            "an error stole board height"
        );
        assert!(
            screen.contains_rect(h.get_by_label(error).rect()),
            "the error message is clipped below the window"
        );
        for shape in &h.output().shapes {
            if let eframe::egui::Shape::Text(text) = &shape.shape
                && text.galley.text() == error
            {
                assert!(
                    shape
                        .clip_rect
                        .contains_rect(Rect::from_min_size(text.pos, text.galley.size())),
                    "the status panel clips the painted error message"
                );
            }
        }
        h.state_mut().snapshot.error = None;
        h.run();
        if let Some(path) = std::env::var_os("KATASTRO_LAYOUT_PREVIEW")
            && window == Vec2::new(1600.0, 900.0)
        {
            h.render().unwrap().save(path).unwrap();
        }
        drop(h);
        let reopened = imported_state(temp.path(), "(;SZ[9]PB[Alice]PW[Bob];B[cc];W[gg];B[cg])");
        assert_eq!(reopened.review.document().unwrap().selected, branch);
        assert_eq!(
            reopened.review.document().unwrap().mainline,
            vec![0, 1, 2, 3]
        );
    }
}

#[test]
fn narrow_sidebar_keeps_long_player_names_compact_and_scrolled_analysis_playable() {
    use eframe::egui::{Event, MouseWheelUnit, TouchPhase, vec2};
    let temp = tempfile::TempDir::new().unwrap();
    let black = "Alice with a very long player name that needs to fit in one column";
    let white = "Bob with another very long player name that needs to fit in one column";
    let sgf = format!("(;SZ[9]PB[{black}]PW[{white}];B[cc];W[gg];B[cg])");
    let mut state = imported_state(temp.path(), &sgf);
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            score_lead: 2.5,
            winrate: 0.6,
            suggestions: suggestions(),
        },
    );
    let mut h = state.harness(vec2(900.0, 680.0));
    for label in [
        format!("Black player: {black}"),
        format!("White player: {white}"),
    ] {
        let player = h.get_by_label(&label).rect();
        assert!(
            player.height() <= 26.0,
            "a long player name consumes the analysis area: {player:?}"
        );
        assert!(
            player.max.x < 900.0,
            "a player name spills out of the sidebar"
        );
    }
    let board = h.get_by_label("Go board").rect();
    let tree = h.get_by_label("Timeline viewport").rect();
    let next = h.get_by_label("Next move").rect();
    let score = h.get_by_label("Score lead chart").rect();
    h.event(Event::PointerMoved(score.center()));
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -300.0),
        phase: TouchPhase::Move,
        modifiers: Default::default(),
    });
    h.run();
    assert_eq!(h.get_by_label("Go board").rect(), board);
    assert_eq!(h.get_by_label("Timeline viewport").rect(), tree);
    assert_eq!(h.get_by_label("Next move").rect(), next);
    let candidate = h.get_by_label("1  D6").rect();
    assert!(
        candidate.max.y < next.min.y,
        "scrolled candidate overlaps the fixed move controls"
    );
    h.get_by_label("1  D6").click();
    h.run();
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(3, 3)),
        Some(Color::Black)
    );
    let branch = h.state().review.document().unwrap().selected;
    h.get_by_label("AI moves").click();
    h.run();
    h.set_size(vec2(1600.0, 900.0));
    h.run();
    let enlarged = h.get_by_label("Go board").rect();
    assert!(enlarged.min.y <= 16.0 && enlarged.max.y >= 884.0);
    assert!(h.query_by_label("AI suggestion 1: D6").is_none());
    h.get_by_label("Previous move").click();
    h.run();
    assert_eq!(h.state().review.document().unwrap().selected, 0);
    assert!(
        h.query_by_label("AI suggestion 1: D6").is_none(),
        "resizing reset the display toggle"
    );
    h.get_by_label("AI moves").click();
    h.run();
    assert!(h.query_by_label("AI suggestion 1: D6").is_some());
    drop(h);
    let reopened = imported_state(temp.path(), &sgf);
    assert_eq!(
        reopened.review.document().unwrap().nodes[0].children,
        vec![1, branch]
    );
}

#[test]
fn reordered_children_keep_the_played_line_preview_navigation_and_top_row() {
    let temp = tempfile::TempDir::new().unwrap();
    let source = temp.path().join("game.sgf");
    std::fs::write(&source, b"(;SZ[9];B[cc];W[gg];B[cg])").unwrap();
    let reviews = temp.path().join("reviews");
    let cache = temp.path().join("cache");
    let mut seed = Review::new(&reviews, &cache).unwrap();
    seed.import(&source).unwrap();
    let source_key = seed.document().unwrap().source_identity().unwrap();
    let mainline = seed.document().unwrap().mainline.clone();
    let branch = seed.play(Some(Point::new(3, 3))).unwrap();
    let leaf = seed.play(Some(Point::new(4, 4))).unwrap();
    seed.select(0).unwrap();
    let mut saved = seed.document().unwrap().clone();
    saved.nodes[0].children.reverse();
    drop(seed);
    // A persisted child ordering must not supersede the separately frozen main line.
    let db = rusqlite::Connection::open(&reviews).unwrap();
    db.execute(
        "UPDATE documents SET document=?1 WHERE id=?2",
        [serde_json::to_string(&saved).unwrap(), source_key],
    )
    .unwrap();
    drop(db);
    let client = Client::spawn(reviews.clone(), cache.clone(), EngineConfig::default());
    client.send(Command::Open(source.clone())).unwrap();
    let snapshot = until(&client, |s| s.document.is_some());
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(1200.0, 820.0))
        .build_ui_state(
            |ui, state: &mut WorkerUi| state.render(ui),
            WorkerUi::new(client, snapshot),
        );
    h.get_by_label("Next recorded move: Black C7");
    assert!(
        h.get_by_label("Tree node 1").rect().center().y
            < h.get_by_label(&format!("Tree node {branch}"))
                .rect()
                .center()
                .y,
        "the imported continuation must stay on the top row after child reordering"
    );
    h.get_by_label("Next move").click();
    h.run();
    let next = until(&h.state().client, |s| {
        s.document.as_ref().is_some_and(|d| d.selected != 0)
    });
    assert_eq!(next.document.as_ref().unwrap().selected, mainline[1]);
    assert_eq!(
        next.board.as_ref().unwrap().stone(Point::new(2, 2)),
        Some(Color::Black)
    );
    assert_eq!(next.board.as_ref().unwrap().stone(Point::new(3, 3)), None);
    h.state_mut().snapshot = next;
    h.run();
    h.get_by_label("Next recorded move: White G3");
    h.get_by_label(&format!("Tree node {branch}")).click();
    h.run();
    let selected = until(&h.state().client, |s| {
        s.document.as_ref().is_some_and(|d| d.selected == branch)
    });
    h.state_mut().snapshot = selected;
    h.run();
    h.get_by_label("Next recorded move: White E5");
    h.get_by_label("Next move").click();
    h.run();
    let next = until(&h.state().client, |s| {
        s.document.as_ref().is_some_and(|d| d.selected != branch)
    });
    assert_eq!(next.document.as_ref().unwrap().selected, leaf);
    assert_eq!(
        next.board.as_ref().unwrap().stone(Point::new(4, 4)),
        Some(Color::White)
    );
    drop(h);
    let mut reopened = Review::new(&reviews, &cache).unwrap();
    reopened.import(&source).unwrap();
    assert_eq!(reopened.document().unwrap().selected, leaf);
    assert_eq!(reopened.document().unwrap().mainline, mainline);
    assert!(
        mainline
            .iter()
            .all(|id| reopened.document().unwrap().layout()[*id].row == 0)
    );
    let exported_path = temp.path().join("exported.sgf");
    reopened.export(&exported_path).unwrap();
    let exported = katastro::Document::parse(&std::fs::read(exported_path).unwrap()).unwrap();
    assert_eq!(
        exported.board(*exported.mainline.last().unwrap()).unwrap(),
        reopened
            .document()
            .unwrap()
            .board(*mainline.last().unwrap())
            .unwrap(),
        "export must keep the frozen played game as its primary continuation"
    );
    assert_eq!(
        exported.nodes.len(),
        reopened.document().unwrap().nodes.len()
    );
}
#[test]
fn keyboard_navigation_and_pass_work_with_loaded_review() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = state(temp.path()).harness(vec2(1200.0, 820.0));
    h.key_press(eframe::egui::Key::ArrowRight);
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 1);
    h.get_by_label("More move actions").click();
    h.run();
    h.get_by_label("Pass").click();
    h.run();
    assert!(
        h.state()
            .snapshot
            .document
            .as_ref()
            .unwrap()
            .nodes
            .last()
            .unwrap()
            .played
            .unwrap()
            .point
            .is_none()
    );
}
const CHART_VARIATION: eframe::egui::Color32 = eframe::egui::Color32::from_rgb(255, 195, 105);

fn forked_tree(root: &Path) -> Harness<'static, State> {
    let sgf = "(;SZ[9];B[cc](;W[gg];B[cg];W[gc](;B[ee];W[ce];B[cd])(;B[fe];W[fd]))(;W[dd];B[ed])(;W[de];B[ef]))";
    Harness::builder()
        .with_size(eframe::egui::vec2(1200.0, 820.0))
        .with_pixels_per_point(2.0)
        .build_ui_state(
            |ui, state: &mut State| state.render(ui),
            imported_state(root, sgf),
        )
}

fn tree_stone(h: &Harness<'_, State>, id: usize) -> eframe::egui::Pos2 {
    let bounds = h.get_by_label(&format!("Tree node {id}")).rect();
    h.output()
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            eframe::egui::Shape::Circle(c) if bounds.contains(c.center) => Some(c.center),
            _ => None,
        })
        .expect("move should have a visible stone")
}

// Sample connector strokes in paint order, including a shared stem where the
// inactive sibling could otherwise cover up the selected path.
fn tree_edge_at(h: &Harness<'_, State>, at: eframe::egui::Pos2) -> Option<eframe::egui::Color32> {
    use eframe::egui::{Shape, epaint::ColorMode};
    h.output()
        .shapes
        .iter()
        .rev()
        .filter(|s| s.clip_rect.contains(at))
        .find_map(|s| {
            let (points, width, color) = match &s.shape {
                Shape::LineSegment { points, stroke } => (&points[..], stroke.width, stroke.color),
                Shape::Path(path) if !path.closed => {
                    let ColorMode::Solid(color) = path.stroke.color else {
                        return None;
                    };
                    (path.points.as_slice(), path.stroke.width, color)
                }
                _ => return None,
            };
            points
                .windows(2)
                .any(|pair| {
                    let direction = pair[1] - pair[0];
                    let t = ((at - pair[0]).dot(direction) / direction.length_sq()).clamp(0.0, 1.0);
                    at.distance(pair[0] + t * direction) <= width / 2.0 + 0.5
                })
                .then_some(color)
        })
}

#[test]
fn tree_forks_run_between_columns_and_keep_unrelated_stones_clear() {
    let temp = tempfile::TempDir::new().unwrap();
    let h = forked_tree(temp.path());
    let parent = tree_stone(&h, 1);
    let first_branch = tree_stone(&h, 10);
    let second_branch = tree_stone(&h, 12);
    let gap = parent.lerp(first_branch, 0.5);
    assert!(
        tree_edge_at(&h, gap).is_some(),
        "the fork should descend between move columns"
    );
    assert!(
        tree_edge_at(&h, eframe::egui::pos2(parent.x, gap.y)).is_none(),
        "the fork runs down the parent column through stone labels"
    );
    let between_siblings = first_branch.lerp(second_branch, 0.5);
    assert!(
        tree_edge_at(&h, between_siblings).is_none(),
        "siblings appear directly connected"
    );

    // Two consecutive turns have one-move alternatives on the same row.
    let h = Harness::builder().build_ui_state(
        |ui, state: &mut State| state.render(ui),
        imported_state(
            temp.path(),
            "(;SZ[9];B[cc](;W[gg](;B[cg])(;B[ed]))(;W[dd]))",
        ),
    );
    let first = tree_stone(&h, 5);
    let next = tree_stone(&h, 4);
    assert_eq!(first.y, next.y);
    assert!(
        tree_edge_at(&h, first.lerp(next, 0.5)).is_none(),
        "independent forks sharing a row appear to continue into each other"
    );
}

// Find the center of the visible highlight by sampling across its painted width.
fn selected_fork_x(h: &Harness<'_, State>, left: f32, right: f32, y: f32) -> f32 {
    let mut hits = (0..=((right - left) * 4.0) as usize)
        .map(|i| left + i as f32 * 0.25)
        .filter(|x| tree_edge_at(h, eframe::egui::pos2(*x, y)) == Some(CHART_VARIATION));
    let first = hits.next().expect("the selected fork has a gap");
    (first + hits.next_back().unwrap_or(first)) / 2.0
}

#[test]
fn short_and_tall_forks_turn_smoothly_through_the_selected_route() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = forked_tree(temp.path());
    let parent = tree_stone(&h, 1);
    for (branch, point) in [(10, Point::new(3, 3)), (12, Point::new(3, 4))] {
        h.get_by_label(&format!("Tree node {branch}")).click();
        h.run();
        assert_eq!(
            h.state().snapshot.board.as_ref().unwrap().stone(point),
            Some(Color::White)
        );
        let child = tree_stone(&h, branch);

        // Trace only the exposed part of the connector, clear of the endpoint stones.
        let centers: Vec<_> = (10..=(child.y - parent.y) as usize - 10)
            .step_by(2)
            .map(|dy| selected_fork_x(&h, parent.x, child.x, parent.y + dy as f32))
            .collect();
        let directions: Vec<_> = centers
            .windows(2)
            .map(|w| ((w[1] - w[0]) / 2.0).atan().to_degrees())
            .collect();
        let sharpest_turn = directions
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(
            sharpest_turn < 16.0,
            "fork to node {branch} kinks by {sharpest_turn:.1} degrees in two points"
        );
        // A straight diagonal is smooth but would never turn down into the gutter.
        assert!(
            directions.iter().any(|angle| angle.abs() < 12.0),
            "fork to node {branch} never approaches the vertical stem"
        );
    }
}

#[test]
fn selecting_a_branch_highlights_its_route_back_to_the_fork() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = forked_tree(temp.path());
    let first_line = tree_stone(&h, 10).lerp(tree_stone(&h, 11), 0.5);
    let second_line = tree_stone(&h, 12).lerp(tree_stone(&h, 13), 0.5);
    let shared_stem = tree_stone(&h, 1).lerp(tree_stone(&h, 10), 0.5);
    for (leaf, played, active, other) in [
        (11, Point::new(4, 3), first_line, second_line),
        (13, Point::new(4, 5), second_line, first_line),
    ] {
        h.get_by_label(&format!("Tree node {leaf}")).click();
        h.run();
        assert_eq!(
            h.state().snapshot.board.as_ref().unwrap().stone(played),
            Some(Color::Black)
        );
        assert_eq!(
            tree_edge_at(&h, active),
            Some(CHART_VARIATION),
            "selected branch lost its trace"
        );
        assert_eq!(
            tree_edge_at(&h, shared_stem),
            Some(CHART_VARIATION),
            "trace stops short of the fork"
        );
        let inactive = tree_edge_at(&h, other).expect("the alternative must remain visible");
        assert_ne!(inactive, CHART_VARIATION);
    }
    if let Some(path) = std::env::var_os("KATASTRO_TREE_PREVIEW") {
        h.remove_cursor();
        h.run();
        h.render().unwrap().save(path).unwrap();
    }
    h.get_by_label("Tree node 2").click();
    h.run();
    assert_eq!(h.state().review.document().unwrap().selected, 2);
    assert_ne!(tree_edge_at(&h, shared_stem), Some(CHART_VARIATION));
}

fn game_chart_color(score: bool) -> eframe::egui::Color32 {
    if score {
        eframe::egui::Color32::from_rgb(95, 206, 175)
    } else {
        eframe::egui::Color32::from_rgb(126, 167, 244)
    }
}
fn chart_label(score: bool) -> &'static str {
    if score {
        "Score lead chart"
    } else {
        "Winrate chart"
    }
}
fn variation_state(root: &Path) -> State {
    let mut state = imported_state(root, "(;SZ[9];B[cc];W[gg];B[cg];W[gc])");
    state.review.select(1).unwrap();
    for point in [Point::new(3, 3), Point::new(4, 4), Point::new(5, 5)] {
        state.review.play(Some(point)).unwrap();
    }
    state.review.select(5).unwrap();
    state.sync();
    for (id, score_lead, winrate) in [
        (0, 0.0, 0.2),
        (1, 1.0, 0.3),
        (2, 2.0, 0.4),
        (3, 3.0, 0.5),
        (4, 4.0, 0.6),
        (5, -1.0, 0.25),
        (6, -2.0, 0.15),
        (7, -3.0, 0.05),
    ] {
        state.snapshot.values.insert(
            id,
            katastro::Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits: 64,
                score_lead,
                winrate,
                suggestions: vec![],
            },
        );
    }
    state
}
fn chart_paths<'a>(
    h: &'a Harness<'_, State>,
    score: bool,
    color: eframe::egui::Color32,
) -> Vec<&'a eframe::egui::epaint::PathShape> {
    let bounds = h.get_by_label(chart_label(score)).rect();
    h.output()
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            eframe::egui::Shape::Path(path)
                if !path.closed
                    && path.stroke.color == eframe::egui::epaint::ColorMode::Solid(color)
                    && path.points.iter().all(|point| bounds.contains(*point)) =>
            {
                Some(path)
            }
            _ => None,
        })
        .collect()
}
fn chart_lines(
    h: &Harness<'_, State>,
    score: bool,
    color: eframe::egui::Color32,
) -> Vec<Vec<eframe::egui::Pos2>> {
    chart_paths(h, score, color)
        .iter()
        .map(|path| path.points.clone())
        .collect()
}

fn y_axis_labels<'a>(h: &'a Harness<'_, State>, score: bool) -> Vec<(&'a str, eframe::egui::Rect)> {
    let plot = h.get_by_label(chart_label(score)).rect();
    let mut labels: Vec<_> = h
        .output()
        .shapes
        .iter()
        .filter_map(|shape| {
            let eframe::egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            let rect = eframe::egui::Rect::from_min_size(text.pos, text.galley.size());
            ((plot.left() - 12.0..=plot.left()).contains(&rect.right())
                && plot.y_range().contains(rect.center().y)
                && shape.clip_rect.contains_rect(rect))
            .then_some((text.galley.text(), rect))
        })
        .collect();
    labels.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    assert!(
        labels.windows(2).all(|p| p[0].1.bottom() <= p[1].1.top()),
        "vertical labels overlap: {labels:?}"
    );
    labels
}

#[test]
fn review_score_axis_labels_intermediate_leads_as_the_range_changes() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = variation_state(temp.path()).harness(vec2(1200.0, 860.0));
    for (low, high) in [(-5.0, 5.0), (-6.0, 6.0), (-36.0, 78.0)] {
        for (id, lead) in [(0, low), (1, high)] {
            h.state_mut()
                .snapshot
                .values
                .get_mut(&id)
                .unwrap()
                .score_lead = lead;
        }
        h.run();
        let labels = y_axis_labels(&h, true);
        let values: Vec<f64> = labels
            .iter()
            .map(|(text, _)| text.replace('−', "-").parse().unwrap())
            .collect();
        assert!(
            values.contains(&0.0)
                && values.iter().any(|&v| low < v && v < 0.0)
                && values.iter().any(|&v| 0.0 < v && v < high),
            "expected intermediate point labels on both sides of zero for {low} to {high}, saw {values:?}"
        );
        let lines = chart_lines(&h, true, game_chart_color(true));
        let (bottom, top) = (lines[0][0].y, lines[0][1].y);
        for ((_, rect), value) in labels.iter().zip(values) {
            let expected_y = bottom + (top - bottom) * ((value - low) / (high - low)) as f32;
            assert!(
                (rect.center().y - expected_y).abs() < 1.5,
                "misplaced {value}-point label"
            );
        }
    }
}

#[test]
fn review_winrate_axis_centers_even_games_and_labels_each_players_advantage() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = variation_state(temp.path());
    state.review.select(2).unwrap();
    state.sync();
    for (id, chance) in [1.0, 0.75, 0.5, 0.25, 0.0].into_iter().enumerate() {
        state.snapshot.values.get_mut(&id).unwrap().winrate = chance;
    }
    let mut h = state.harness(vec2(1200.0, 860.0));
    let labels = y_axis_labels(&h, false);
    let lines = chart_lines(&h, false, game_chart_color(false));
    assert_eq!(lines[0].len(), 5);
    assert!(lines[0].windows(2).all(|pair| pair[0].y < pair[1].y));
    assert_eq!(
        labels.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        ["100", "50", "0", "50", "100"],
        "the heading supplies the player and unit for the numeric winrate scale"
    );
    for (point, (text, rect)) in lines[0].iter().zip(&labels) {
        assert!(
            (point.y - rect.center().y).abs() < 1.5,
            "wrong winrate at {text}"
        );
    }
    let plot = h.get_by_label("Winrate chart").rect();
    assert!((lines[0][2].y - plot.center().y).abs() < 1.5);
    let score_plot = h.get_by_label("Score lead chart").rect();
    assert!(
        (plot.left() - score_plot.left()).abs() < 1.0,
        "the wider winrate labels shifted the move axis relative to the score chart"
    );

    let top_label = labels.first().unwrap().1.center();
    let drag_to = top_label + vec2(0.0, 24.0);
    h.hover_at(top_label);
    h.step();
    h.drag_at(top_label);
    h.step();
    h.hover_at(drag_to);
    h.step();
    h.drop_at(drag_to);
    h.run();
    assert!(
        y_axis_labels(&h, false)
            .iter()
            .any(|(text, rect)| *text == "0" && (rect.center().y - plot.center().y).abs() < 1.5),
        "dragging the winrate axis moved even odds away from the midline"
    );
}

#[test]
fn review_charts_use_a_compact_numeric_scale_and_one_row_for_the_stone_key() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = variation_state(temp.path()).harness(vec2(1200.0, 1000.0));
    let tree = h.get_by_label("Timeline viewport").rect();
    let divider = eframe::egui::pos2(tree.left() - 14.0, tree.center().y);
    let narrow = divider + vec2(100.0, 0.0);
    h.hover_at(divider);
    h.run_steps(2);
    h.drag_at(divider);
    h.step();
    h.hover_at(narrow);
    h.step();
    h.drop_at(narrow);
    h.run();
    assert!(h.get_by_label("Timeline viewport").rect().width() <= 302.0);

    let left = h.get_by_label("SCORE LEAD · POINTS").rect().left();
    for name in ["Score lead chart", "Winrate chart"] {
        let plot = h.get_by_label(name).rect();
        let gutter = plot.left() - left;
        assert!(
            gutter <= 34.0,
            "{name} loses {gutter} points of width to axis labels"
        );
    }
    let plot = h.get_by_label("Winrate chart").rect();
    let heading = h.get_by_label("WINRATE ADVANTAGE (%)").rect();
    let mut previous = heading;
    for (name, white) in [("Black up", false), ("White down", true)] {
        let text = h.get_by_label(name).rect();
        assert!(heading.y_range().contains(text.center().y) && text.right() <= plot.right());
        let icon =
            eframe::egui::Rect::from_x_y_ranges(previous.right()..=text.left(), text.y_range());
        assert!(
            has_circle(&h, icon, |c| c.radius >= 3.0
                && c.fill.a() == 255
                && (c.fill.r() > 200) == white),
            "missing {name} stone on the chart heading"
        );
        previous = text;
    }

    // A wider score label may take more room, but the same move should still line up.
    h.state_mut()
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .score_lead = -280.0;
    h.run_steps(3);
    let score = h.get_by_label("Score lead chart").rect();
    let winrate = h.get_by_label("Winrate chart").rect();
    assert!(
        (score.left() - winrate.left()).abs() < 1.0,
        "wide score labels misaligned the move axes: {score:?}, {winrate:?}"
    );
}

fn chart_position(
    prefix: &[eframe::egui::Pos2],
    score: bool,
    x: f32,
    y: f32,
) -> eframe::egui::Pos2 {
    // The fixture's shared positions are (0,0),(1,1) points or (0,20),(1,30) percent.
    let (baseline, step) = if score { (0.0, 1.0) } else { (20.0, 10.0) };
    eframe::egui::pos2(
        prefix[0].x + x * (prefix[1].x - prefix[0].x),
        prefix[0].y + (y - baseline) / step * (prefix[1].y - prefix[0].y),
    )
}
fn assert_chart_line(
    h: &Harness<'_, State>,
    score: bool,
    color: eframe::egui::Color32,
    expected: &[[f32; 2]],
) {
    let prefix = chart_lines(h, score, game_chart_color(score));
    assert!(!prefix.is_empty(), "shared game prefix disappeared");
    let lines = chart_lines(h, score, color);
    assert_eq!(
        lines.len(),
        1,
        "missing or extra curve in {}: {lines:?}",
        chart_label(score)
    );
    assert_eq!(
        lines[0].len(),
        expected.len(),
        "wrong continuation in {}",
        chart_label(score)
    );
    for (actual, [x, y]) in lines[0].iter().zip(expected) {
        let expected = chart_position(&prefix[0], score, *x, *y);
        assert!(
            actual.distance(expected) < 0.1,
            "wrong assessment or move index: {actual:?} versus {expected:?}"
        );
    }
}
#[test]
fn variation_charts_dim_only_the_original_future_and_highlight_the_saved_continuation() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = variation_state(temp.path()).harness(vec2(1200.0, 1100.0));
    for score in [true, false] {
        assert_eq!(
            chart_lines(&h, score, game_chart_color(score))[0].len(),
            2,
            "the original future is still highlighted after the branch point"
        );
        assert_chart_line(
            &h,
            score,
            game_chart_color(score).gamma_multiply(0.3),
            if score {
                &[[1.0, 1.0], [2.0, 2.0], [3.0, 3.0], [4.0, 4.0]]
            } else {
                &[[1.0, 30.0], [2.0, 40.0], [3.0, 50.0], [4.0, 60.0]]
            },
        );
        assert_chart_line(
            &h,
            score,
            CHART_VARIATION,
            if score {
                &[[1.0, 1.0], [2.0, -1.0], [3.0, -2.0], [4.0, -3.0]]
            } else {
                &[[1.0, 30.0], [2.0, 25.0], [3.0, 15.0], [4.0, 5.0]]
            },
        );
        let prefix = chart_lines(&h, score, game_chart_color(score));
        let selected = chart_position(&prefix[0], score, 2.0, if score { -1.0 } else { 25.0 });
        assert!(
            has_circle(&h, h.get_by_label(chart_label(score)).rect(), |c| c.fill
                == eframe::egui::Color32::WHITE
                && c.radius == 4.0
                && c.center.distance(selected) < 0.1),
            "selected variation has no marker on its own assessment"
        );
    }
    if let Some(path) = std::env::var_os("KATASTRO_CHART_PREVIEW") {
        h.run();
        h.render().unwrap().save(path).unwrap();
    }
}
#[test]
fn variation_charts_follow_nested_selection_and_restore_after_reopen() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = variation_state(temp.path());
    state.review.select(5).unwrap();
    state.review.play(Some(Point::new(4, 3))).unwrap();
    state.review.play(Some(Point::new(5, 3))).unwrap();
    state.review.select(8).unwrap();
    state.snapshot.values.insert(
        8,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            score_lead: -4.0,
            winrate: 0.1,
            suggestions: vec![],
        },
    );
    state.snapshot.values.insert(
        9,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            score_lead: -5.0,
            winrate: 0.0,
            suggestions: vec![],
        },
    );
    let values = state.snapshot.values.clone();
    drop(state);
    let mut reopened = imported_state(temp.path(), "(;SZ[9];B[cc];W[gg];B[cg];W[gc])");
    reopened.snapshot.values = values;
    assert_eq!(reopened.review.document().unwrap().selected, 8);
    let mut h = reopened.harness(vec2(1200.0, 1100.0));
    for score in [true, false] {
        assert_chart_line(
            &h,
            score,
            CHART_VARIATION,
            if score {
                &[[1.0, 1.0], [2.0, -1.0], [3.0, -4.0], [4.0, -5.0]]
            } else {
                &[[1.0, 30.0], [2.0, 25.0], [3.0, 10.0], [4.0, 0.0]]
            },
        );
    }
    h.get_by_label("Tree node 6").click();
    h.run();
    assert_chart_line(
        &h,
        true,
        CHART_VARIATION,
        &[[1.0, 1.0], [2.0, -1.0], [3.0, -2.0], [4.0, -3.0]],
    );
    h.get_by_label("Tree node 3").click();
    h.run();
    for score in [true, false] {
        assert!(chart_lines(&h, score, CHART_VARIATION).is_empty());
        assert!(chart_lines(&h, score, game_chart_color(score).gamma_multiply(0.3)).is_empty());
        assert_eq!(
            chart_lines(&h, score, game_chart_color(score))[0].len(),
            5,
            "returning to the played game must restore the full original curve"
        );
    }
}
#[test]
fn variation_chart_gaps_remain_disconnected_and_zero_results_refine_in_place() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = variation_state(temp.path());
    state.snapshot.values.remove(&3);
    state.snapshot.values.remove(&6);
    let played_end = state.snapshot.values.get_mut(&4).unwrap();
    played_end.score_lead = 0.0;
    played_end.winrate = 0.0;
    let mut h = state.harness(vec2(1200.0, 1100.0));
    for score in [true, false] {
        assert_chart_line(
            &h,
            score,
            CHART_VARIATION,
            if score {
                &[[1.0, 1.0], [2.0, -1.0]]
            } else {
                &[[1.0, 30.0], [2.0, 25.0]]
            },
        );
        let prefix = chart_lines(&h, score, game_chart_color(score));
        let played = game_chart_color(score).gamma_multiply(0.3);
        assert_chart_line(
            &h,
            score,
            played,
            if score {
                &[[1.0, 1.0], [2.0, 2.0]]
            } else {
                &[[1.0, 30.0], [2.0, 40.0]]
            },
        );
        let zero = chart_position(&prefix[0], score, 4.0, 0.0);
        assert!(
            has_circle(&h, h.get_by_label(chart_label(score)).rect(), |c| c.fill
                == played
                && c.center.distance(zero) < 0.1),
            "isolated zero on the played game was hidden"
        );
        let end = chart_position(&prefix[0], score, 4.0, if score { -3.0 } else { 5.0 });
        assert!(
            has_circle(&h, h.get_by_label(chart_label(score)).rect(), |c| c.fill
                == CHART_VARIATION
                && c.center.distance(end) < 0.1),
            "an isolated evaluated branch position was hidden"
        );
    }
    h.state_mut().snapshot.values.insert(
        6,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            score_lead: 0.0,
            winrate: 0.0,
            suggestions: vec![],
        },
    );
    h.run();
    for score in [true, false] {
        assert_chart_line(
            &h,
            score,
            CHART_VARIATION,
            if score {
                &[[1.0, 1.0], [2.0, -1.0], [3.0, 0.0], [4.0, -3.0]]
            } else {
                &[[1.0, 30.0], [2.0, 25.0], [3.0, 0.0], [4.0, 5.0]]
            },
        );
    }
}
fn click_at(h: &mut Harness<'_, State>, pos: eframe::egui::Pos2) {
    h.event(eframe::egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(eframe::egui::Event::PointerButton {
            pos,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: eframe::egui::Modifiers::NONE,
        });
    }
    h.run();
}
fn assert_chart_stroke(
    h: &Harness<'_, State>,
    score: bool,
    color: eframe::egui::Color32,
    max_width: f32,
) {
    let widths: Vec<_> = chart_paths(h, score, color)
        .iter()
        .map(|path| path.stroke.width)
        .collect();
    assert!(!widths.is_empty(), "the chart curve must remain visible");
    assert!(
        widths.iter().all(|w| *w > 0.0 && *w <= max_width),
        "{} curve is too bold: {widths:?}; expected at most {max_width} points",
        chart_label(score)
    );
}
#[test]
fn thinner_chart_curves_still_select_the_corresponding_position() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = variation_state(temp.path()).harness(vec2(1200.0, 1100.0));
    for score in [true, false] {
        h.event(eframe::egui::Event::PointerGone);
        h.run();
        assert_chart_stroke(&h, score, game_chart_color(score), 1.5);
        assert_chart_stroke(&h, score, game_chart_color(score).gamma_multiply(0.3), 1.0);
        assert_chart_stroke(&h, score, CHART_VARIATION, 2.0);
        let prefix = chart_lines(&h, score, game_chart_color(score));
        let variation = chart_position(&prefix[0], score, 3.0, if score { -2.0 } else { 15.0 });
        click_at(&mut h, variation);
        assert_eq!(
            h.state().review.document().unwrap().selected,
            6,
            "clicking the highlighted assessment selected the original game instead"
        );
        let prefix = chart_lines(&h, score, game_chart_color(score));
        let original = chart_position(&prefix[0], score, 3.0, if score { 3.0 } else { 50.0 });
        click_at(&mut h, original);
        assert_eq!(h.state().review.document().unwrap().selected, 3);
        h.event(eframe::egui::Event::PointerGone);
        h.run();
        assert_chart_stroke(&h, score, game_chart_color(score), 1.5);
        h.get_by_label("Tree node 5").click();
        h.run();
    }
}
#[test]
fn variation_charts_extend_through_a_branch_longer_than_the_original_game() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = variation_state(temp.path());
    state.review.select(7).unwrap();
    for score_lead in [-4.0, -5.0, -6.0] {
        let id = state.review.play(None).unwrap();
        state.snapshot.values.insert(
            id,
            katastro::Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits: 64,
                score_lead,
                winrate: 0.0,
                suggestions: vec![],
            },
        );
    }
    state.review.select(5).unwrap();
    state.sync();
    let mut h = state.harness(vec2(1200.0, 1100.0));
    assert_chart_line(
        &h,
        true,
        CHART_VARIATION,
        &[
            [1.0, 1.0],
            [2.0, -1.0],
            [3.0, -2.0],
            [4.0, -3.0],
            [5.0, -4.0],
            [6.0, -5.0],
            [7.0, -6.0],
        ],
    );
    let prefix = chart_lines(&h, true, game_chart_color(true));
    let end = chart_position(&prefix[0], true, 7.0, -6.0);
    assert!(
        h.get_by_label(chart_label(true)).rect().contains(end),
        "branch assessment was clipped to original length"
    );
    click_at(&mut h, end);
    assert_eq!(
        h.state().review.document().unwrap().selected,
        10,
        "the chart cannot navigate beyond the original game's final move"
    );
}

#[test]
fn horizontal_navigation_keeps_the_selected_timeline_node_in_view() {
    let temp = tempfile::TempDir::new().unwrap();
    let sgf = format!("(;SZ[9]{})", ";B[];W[]".repeat(60));
    let mut h = imported_state(temp.path(), &sgf).harness(vec2(1200.0, 820.0));
    for _ in 0..80 {
        h.key_press(eframe::egui::Key::ArrowRight);
        h.run();
    }
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 80);
    let selected = h
        .query_by_label("Tree node 80")
        .expect("the current move scrolled out of the timeline")
        .rect();
    assert!(
        h.get_by_label("Timeline viewport")
            .rect()
            .contains_rect(selected.expand(2.0))
    );
    // A tree click must not steal the navigation keys from the review.
    h.get_by_label("Tree node 80").click();
    h.run();
    for _ in 0..80 {
        h.key_press(eframe::egui::Key::ArrowLeft);
        h.run();
    }
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 0);
    let root = h.get_by_label("Tree node 0").rect();
    assert!(
        h.get_by_label("Timeline viewport")
            .rect()
            .contains_rect(root.expand(2.0))
    );
}

#[test]
fn up_down_selects_variations_in_the_same_column_and_survives_reopen() {
    let temp = tempfile::TempDir::new().unwrap();
    let sgf = "(;SZ[9];B[cc](;W[gg];B[cg];W[gc])(;W[dd](;B[ee];W[ff])(;B[ed];W[fd]))(;W[ce]))";
    let mut state = imported_state(temp.path(), sgf);
    state.review.select(3).unwrap();
    state.sync();
    let mut h = state.harness(vec2(1200.0, 820.0));
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 6);
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(4, 4)),
        Some(Color::Black)
    );
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 8);
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(
        h.state().snapshot.document.as_ref().unwrap().selected,
        8,
        "bottom boundary must not wrap"
    );
    h.key_press(eframe::egui::Key::ArrowUp);
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 6);
    h.get_by_label("Tree node 2").click();
    h.run();
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 5);
    h.key_press(eframe::egui::Key::ArrowDown);
    h.run();
    assert_eq!(
        h.state().snapshot.document.as_ref().unwrap().selected,
        10,
        "skip rows with no node in this column"
    );
    drop(h);
    let reopened = imported_state(temp.path(), sgf);
    assert_eq!(reopened.snapshot.document.as_ref().unwrap().selected, 10);
    assert!(
        reopened
            .snapshot
            .document
            .as_ref()
            .unwrap()
            .layout()
            .iter()
            .filter(|p| p.row == 0)
            .all(|p| reopened
                .snapshot
                .document
                .as_ref()
                .unwrap()
                .mainline
                .contains(&p.id))
    );
}

#[test]
fn analysis_column_stays_fixed_when_playing_and_refining_a_variation() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = state(temp.path());
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            score_lead: 2.5,
            winrate: 0.55,
            suggestions: vec![],
        },
    );
    let mut h = state.harness(vec2(1200.0, 1000.0));
    let score = h.get_by_label("SCORE LEAD · POINTS").rect();
    let winrate = h.get_by_label("WINRATE ADVANTAGE (%)").rect();
    h.get_by_label("Play D6").click();
    h.run();
    let selected = h.state().snapshot.document.as_ref().unwrap().selected;
    assert_eq!(
        h.get_by_label("SCORE LEAD · POINTS").rect(),
        score,
        "awaiting analysis moved the score chart"
    );
    assert_eq!(h.get_by_label("WINRATE ADVANTAGE (%)").rect(), winrate);
    for visits in [1, 64, 256] {
        h.state_mut().snapshot.values.insert(
            selected,
            katastro::Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits,
                score_lead: -12.5,
                winrate: 0.0,
                suggestions: suggestions(),
            },
        );
        h.run();
        assert_eq!(h.get_by_label("SCORE LEAD · POINTS").rect(), score);
        assert_eq!(h.get_by_label("WINRATE ADVANTAGE (%)").rect(), winrate);
    }
}

fn suggestions() -> Vec<katastro::SuggestedMove> {
    [Point::new(3, 3), Point::new(4, 4)]
        .into_iter()
        .map(|point| katastro::SuggestedMove {
            point: Some(point),
            visits: 32,
            winrate: Some(0.6),
            score_lead: Some(2.5),
        })
        .collect()
}
fn policy_reply(
    scheduler: &mut katastro::scheduler::Scheduler,
    occupied: Option<Point>,
    size: usize,
) {
    let request = scheduler.next_request().unwrap().unwrap();
    assert_eq!(request.visits, 1);
    let mut policy = vec![1.0 / (size * size + 1) as f64; size * size + 1];
    if let Some(point) = occupied {
        policy[point.y * size + point.x] = -1.0;
    }
    scheduler
        .accept(&serde_json::json!({
            "id":request.id, "turnNumber":request.targets.keys().next().unwrap(),
            "isDuringSearch":false, "rootInfo":{"visits":1,"winrate":0.5,"scoreLead":2.5},
            "moveInfos":[], "policy":policy,
        }))
        .unwrap();
}
#[test]
fn placing_a_stone_does_not_flood_the_board_when_full_policy_results_arrive() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[19];B[cc];W[gg])");
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.5,
            score_lead: 2.5,
            suggestions: suggestions(),
        },
    );
    let mut h = Harness::builder()
        .with_max_steps(120)
        .with_size(eframe::egui::vec2(1200.0, 1100.0))
        .build_ui_state(|ui, state: &mut State| state.render(ui), state);
    assert!(h.query_by_label("AI suggestion 1: D16").is_some());
    h.get_by_label("Play D16").click();
    h.run();
    let branch = h.state().review.document().unwrap().selected;
    assert!(
        h.query_by_label("AI suggestion 1: D16").is_none(),
        "the parent overlay leaked into the new position"
    );
    let profile = katastro::EngineProfile {
        model_sha256: "model".into(),
        engine_sha256: "engine".into(),
        settings_digest: "black".into(),
    };
    let mut scheduler = katastro::scheduler::Scheduler::new(
        1,
        h.state().review.document().unwrap().clone(),
        profile.clone(),
        h.state().snapshot.values.clone(),
    );
    scheduler.select(h.state().review.document().unwrap().clone());
    policy_reply(&mut scheduler, Some(Point::new(3, 3)), 19);
    assert_eq!(
        scheduler.values[&branch].suggestions.len(),
        361,
        "the early result must retain every legal preview, including Pass"
    );
    h.state_mut().snapshot.values = scheduler.values.clone();
    h.step();
    let viewport = h.get_by_label("AI candidate list").rect();
    assert!(
        painted_text_in(&h, viewport)
            .iter()
            .any(|text| text.contains("Policy preview")),
        "early previews vanished from the sidebar"
    );
    assert!(
        h.query_by_label("50.0%").is_some(),
        "hiding previews discarded the early position evaluation"
    );
    for y in 0..19 {
        for x in 0..19 {
            let point = Point::new(x, y);
            if point == Point::new(3, 3) {
                continue;
            }
            let bounds = h.get_by_label(&format!("Play {}", point.gtp(19))).rect();
            assert!(
                !has_circle(&h, bounds, |c| c.fill.a() > 0
                    && c.radius > bounds.width() * 0.3),
                "a policy-only stone flashed at {}",
                point.gtp(19)
            );
        }
    }
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(3, 3)),
        Some(Color::Black)
    );
    h.event(eframe::egui::Event::PointerMoved(viewport.center()));
    h.event(eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -20_000.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    h.run();
    assert!(
        viewport.contains_rect(h.get_by_label("361  Pass").rect()),
        "the full policy list stopped being reachable in the sidebar"
    );
    // As soon as searched move scores arrive, every scored candidate appears,
    // including low-visit estimates and candidates after the fifth.
    let search = scheduler.next_request().unwrap().unwrap();
    let points = [
        Point::new(0, 18),
        Point::new(1, 18),
        Point::new(2, 18),
        Point::new(4, 4),
        Point::new(4, 18),
        Point::new(5, 18),
        Point::new(6, 18),
    ];
    let moves: Vec<_> = points.iter().enumerate().map(|(rank,point)|serde_json::json!({
        "move":point.gtp(19),"order":rank,"visits":if rank == 6 {0}else{1},"winrate":0.5,"scoreLead":1.0,
    })).collect();
    scheduler
        .accept(
            &serde_json::json!({"id":search.id,"turnNumber":1,"isDuringSearch":true,
        "rootInfo":{"visits":8,"winrate":0.5,"scoreLead":2.5},"moveInfos":moves}),
        )
        .unwrap();
    h.state_mut().snapshot.values = scheduler.values.clone();
    h.run();
    for (rank, point) in points.iter().enumerate() {
        assert!(
            h.query_by_label(&format!("AI suggestion {}: {}", rank + 1, point.gtp(19)))
                .is_some(),
            "hiding policy previews hid a searched move too"
        );
    }
    h.get_by_label("Play G1").click();
    h.run();
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(6, 18)),
        Some(Color::White)
    );
    let selected = h.state().review.document().unwrap().selected;
    drop(h);
    assert_eq!(
        imported_state(temp.path(), "(;SZ[19];B[cc];W[gg])")
            .review
            .document()
            .unwrap()
            .selected,
        selected
    );
}
#[test]
fn hidden_policy_preview_does_not_hide_the_recorded_moves_point_delta() {
    for white in [false, true] {
        let temp = tempfile::TempDir::new().unwrap();
        let mut state = imported_state(
            temp.path(),
            if white {
                "(;SZ[9]PL[W];W[dd])"
            } else {
                "(;SZ[9];B[dd])"
            },
        );
        let profile = katastro::EngineProfile {
            model_sha256: "model".into(),
            engine_sha256: "engine".into(),
            settings_digest: "black".into(),
        };
        let mut scheduler = katastro::scheduler::Scheduler::new(
            1,
            state.review.document().unwrap().clone(),
            profile,
            Default::default(),
        );
        policy_reply(&mut scheduler, None, 9);
        state.snapshot.values = scheduler.values;
        state.snapshot.values.insert(
            1,
            katastro::Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits: 64,
                winrate: 0.5,
                score_lead: if white { 2.0 } else { 3.0 },
                suggestions: vec![],
            },
        );
        let h = state.harness(vec2(1200.0, 1100.0));
        let label = if white {
            "Next recorded move: White D6"
        } else {
            "Next recorded move: Black D6"
        };
        let bounds = h.get_by_label(label).rect();
        assert!(
            !has_circle(&h, bounds, |c| c.fill.a() > 0
                && c.radius > bounds.width() * 0.3),
            "an unscored preview filled the recorded move's hollow marker"
        );
        assert_eq!(
            painted_text_in(&h, bounds),
            vec!["+0.5"],
            "a hidden preview suppressed the recorded move's child-based label"
        );
    }
}
fn has_circle(
    h: &Harness<'_, State>,
    rect: eframe::egui::Rect,
    predicate: impl Fn(&eframe::egui::epaint::CircleShape) -> bool,
) -> bool {
    h.output().shapes.iter().any(|shape| matches!(&shape.shape, eframe::egui::Shape::Circle(circle) if rect.contains(circle.center) && predicate(circle)))
}
#[test]
fn board_ai_toggle_starts_on_and_hides_candidates_without_disabling_review_input() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[9]AB[bb]AW[gg];B[cc])");
    let mut ownership = vec![0.0; 81];
    ownership[10] = 0.95;
    ownership[60] = -0.95;
    let value = katastro::Analysis {
        ownership,
        ownership_visits: 256,
        visits: 256,
        winrate: 0.6,
        score_lead: 2.5,
        suggestions: suggestions(),
    };
    state.snapshot.values.insert(0, value.clone());
    let mut h = state.harness(vec2(1200.0, 1100.0));
    let best = h.get_by_label("AI suggestion 1: D6").rect();
    assert!(
        has_circle(&h, best, |c| c.fill.b() > c.fill.r()
            && c.fill.b() > c.fill.g()),
        "AI move circles must be visible by default"
    );
    let controls = [
        h.get_by_label("AI moves").rect(),
        h.get_by_label("Group strength").rect(),
    ];
    assert!((controls[0].center().y - controls[1].center().y).abs() < 0.5);
    let board_before = h.get_by_label("Play D6").rect();
    h.get_by_label("AI moves").click();
    h.run();
    assert!(h.query_by_label("AI suggestion 1: D6").is_none());
    assert!(
        !has_circle(&h, board_before, |c| c.fill.a() > 0),
        "disabling suggestions must remove the actual painted circle"
    );
    assert!(painted_text_in(&h, board_before).is_empty());
    assert_eq!(h.get_by_label("Play D6").rect(), board_before);
    h.get_by_label("1  D6");
    h.get_by_label("Next recorded move: Black C7");
    h.get_by_label("Group strength").click();
    h.run();
    let stone = h.get_by_label("Play B8").rect();
    assert!(has_circle(&h, stone, |c| c.stroke.color.g() > c.stroke.color.r()));
    assert!(
        h.query_by_label("AI suggestion 1: D6").is_none(),
        "group strength must not re-enable suggestions"
    );
    h.get_by_label("1  D6").click();
    h.run();
    let branch = h.state().snapshot.document.as_ref().unwrap().selected;
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(3, 3)),
        Some(Color::Black)
    );
    h.state_mut().snapshot.values.insert(branch, value);
    h.run();
    assert!(
        h.query_by_label("AI suggestion 2: E5").is_none(),
        "the off setting must survive navigation and arriving analysis"
    );
    let empty = h.get_by_label("Play E5").rect();
    assert!(!has_circle(&h, empty, |c| c.fill.a() > 0
        && c.radius > empty.width() * 0.3));
    assert!(painted_text_in(&h, empty).is_empty());
    h.get_by_label("Tree node 0").click();
    h.run();
    assert!(h.query_by_label("AI suggestion 1: D6").is_none());
    let board_before_restore = h.get_by_label("Play D6").rect();
    h.get_by_label("AI moves").click();
    h.run();
    assert!(has_circle(
        &h,
        h.get_by_label("AI suggestion 1: D6").rect(),
        |c| c.fill.b() > c.fill.r() && c.fill.b() > c.fill.g()
    ));
    assert_eq!(h.get_by_label("Play D6").rect(), board_before_restore);
    drop(h);
    let reopened = imported_state(temp.path(), "(;SZ[9]AB[bb]AW[gg];B[cc])");
    let doc = reopened.review.document().unwrap();
    assert_eq!(doc.mainline, vec![0, 1]);
    assert_eq!(
        doc.board(branch).unwrap().stone(Point::new(3, 3)),
        Some(Color::Black),
        "sidebar suggestions must still create persistent variations while board hints are off"
    );
}
#[test]
fn hiding_ai_moves_keeps_an_overlapping_played_moves_hollow_ring_and_point_delta() {
    for white in [false, true] {
        let temp = tempfile::TempDir::new().unwrap();
        let mut state = imported_state(
            temp.path(),
            if white {
                "(;SZ[9]PL[W];W[dd])"
            } else {
                "(;SZ[9];B[dd])"
            },
        );
        let mut moves = suggestions();
        moves[0].score_lead = Some(3.5);
        state.snapshot.values.insert(
            0,
            katastro::Analysis {
                ownership: vec![],
                ownership_visits: 0,
                visits: 256,
                winrate: 0.6,
                score_lead: 2.5,
                suggestions: moves,
            },
        );
        let mut h = state.harness(vec2(900.0, 680.0));
        let label = if white {
            "Next recorded move: White D6"
        } else {
            "Next recorded move: Black D6"
        };
        let expected = if white { "-1.0" } else { "+1.0" };
        let before = h.get_by_label(label).rect();
        assert_eq!(painted_text_in(&h, before), vec![expected]);
        h.get_by_label("AI moves").click();
        h.run();
        let ring = h.get_by_label(label).rect();
        assert_eq!(ring, before);
        assert!(
            !has_circle(&h, ring, |c| c.center.distance(ring.center()) < 0.1
                && c.fill.a() > 0),
            "the played marker must become hollow when the matching AI candidate is hidden"
        );
        assert!(
            marker_radius(&h, ring, true) > 0.0,
            "the recorded move outline must remain drawn"
        );
        assert_eq!(
            painted_text_in(&h, ring),
            vec![expected],
            "hiding a matching AI move must not suppress or duplicate the played move's score"
        );
        h.get_by_label("AI moves").click();
        h.run();
        assert_eq!(
            painted_text_in(&h, h.get_by_label(label).rect()),
            vec![expected]
        );
        assert!(
            has_circle(&h, h.get_by_label(label).rect(), |c| c.fill.b()
                > c.fill.r()
                && c.fill.b() > c.fill.g()),
            "restoring hints must restore the matching blue candidate"
        );
    }
}
#[cfg(unix)]
#[test]
fn disabling_board_ai_moves_allows_background_refinement_to_complete() {
    use std::{io::Write, time::Duration};
    let temp = tempfile::TempDir::new().unwrap();
    let gate = temp.path().join("refinement-gate");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&gate)
            .status()
            .unwrap()
            .success()
    );
    let model = temp.path().join("model");
    std::fs::write(&model, format!("gate-deep:{}", gate.display())).unwrap();
    let source = temp.path().join("game.sgf");
    std::fs::write(&source, "(;SZ[9];B[cc])").unwrap();
    let client = Client::spawn(
        temp.path().join("reviews"),
        temp.path().join("cache"),
        EngineConfig {
            analysis: Default::default(),
            executable: env!("CARGO_BIN_EXE_katastro-test-engine").into(),
            model,
        },
    );
    client.send(Command::OpenAndAnalyze(source)).unwrap();
    let snapshot = until(&client, |s| {
        s.coverage == (2, 2) && s.values.values().all(|v| v.visits >= 64)
    });
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(900.0, 680.0))
        .build_ui_state(
            |ui, state: &mut WorkerUi| state.render(ui),
            WorkerUi::new(client, snapshot),
        );
    h.get_by_label("AI suggestion 1: D6");
    h.get_by_label("AI moves").click();
    h.run();
    assert!(
        h.state().commands_sent == 0,
        "a visual toggle must not issue engine or review commands"
    );
    assert!(h.query_by_label("AI suggestion 1: D6").is_none());
    let (released, ready) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut writer = std::fs::OpenOptions::new().write(true).open(gate).unwrap();
        writer.write_all(&[1]).unwrap();
        released.send(()).unwrap();
    });
    ready
        .recv_timeout(Duration::from_secs(5))
        .expect("the engine must reach the explicit refinement barrier");
    let refined = until(&h.state().client, |s| {
        s.values.values().all(|v| v.visits >= 256)
    });
    assert!(refined.running, "background refinement must remain enabled");
    assert_eq!(refined.coverage, (2, 2));
    h.state_mut().snapshot = refined;
    h.run();
    assert!(
        h.query_by_label("AI suggestion 1: D6").is_none(),
        "new analysis must not reset the visual setting"
    );
    h.get_by_label("1  D6");
}
#[test]
fn rapid_variation_input_gets_visible_playable_hints_before_original_chart_finishes() {
    use katastro::engine::Engine;
    let temp = tempfile::TempDir::new().unwrap();
    let model = temp.path().join("model");
    std::fs::write(&model, b"variation-hints").unwrap();
    let source = temp.path().join("game.sgf");
    std::fs::write(&source, b"(;SZ[9];B[cc])").unwrap();
    let config = EngineConfig {
        analysis: Default::default(),
        executable: env!("CARGO_BIN_EXE_katastro-test-engine").into(),
        model,
    };
    let profile = Engine::profile(&config).unwrap();
    let client = Client::spawn(
        temp.path().join("reviews"),
        temp.path().join("cache"),
        config,
    );
    client
        .send(Command::OpenAndAnalyze(source.clone()))
        .unwrap();
    let snapshot = until(&client, |s| {
        s.diagnostic.as_deref() == Some("fixture: coverage held")
    });
    let mut h = Harness::builder()
        .with_size(eframe::egui::vec2(1200.0, 1100.0))
        .build_ui_state(
            |ui, state: &mut WorkerUi| state.render(ui),
            WorkerUi::new(client, snapshot),
        );
    h.get_by_label("Play D6").click();
    h.run();
    let snapshot = until(&h.state().client, |s| {
        s.diagnostic.as_deref() == Some("fixture: first variation held")
    });
    let first = snapshot.document.as_ref().unwrap().selected;
    assert_eq!(
        snapshot.board.as_ref().unwrap().stone(Point::new(3, 3)),
        Some(Color::Black)
    );
    h.state_mut().snapshot = snapshot;
    h.run();
    h.get_by_label("Play E5").click();
    h.run();
    let snapshot = until(&h.state().client, |s| {
        s.document.as_ref().is_some_and(|d| {
            d.selected != first
                && s.values.get(&d.selected).is_some_and(|v| {
                    v.visits >= 64 && v.suggestions.iter().any(|m| m.score_lead.is_some())
                })
        })
    });
    let second = snapshot.document.as_ref().unwrap().selected;
    assert_eq!(snapshot.coverage, (0, 2));
    assert!(snapshot.running);
    h.state_mut().snapshot = snapshot;
    h.run();
    let marker = h.get_by_label("AI suggestion 1: F5").rect();
    assert!(
        h.output().shapes.iter().any(|shape| matches!(
            &shape.shape, eframe::egui::Shape::Circle(c)
                if marker.contains(c.center) && c.fill.a() == 255
                    && c.fill.b() > c.fill.r() && c.fill.b() > c.fill.g()
        )),
        "the current variation must show its blue top candidate"
    );
    assert!(
        h.output().shapes.iter().any(|shape| matches!(
            &shape.shape, eframe::egui::Shape::Text(t)
                if marker.contains(t.pos) && t.galley.text() == "+1.5"
        )),
        "the visible hint must have the moving player's point delta"
    );
    h.get_by_label("1  F5").click();
    h.run();
    let played = until(&h.state().client, |s| {
        s.board
            .as_ref()
            .is_some_and(|b| b.stone(Point::new(5, 4)) == Some(Color::Black))
    });
    assert_eq!(played.document.as_ref().unwrap().mainline, vec![0, 1]);
    drop(h);
    let mut reopened =
        Review::new(&temp.path().join("reviews"), &temp.path().join("cache")).unwrap();
    reopened.import(&source).unwrap();
    let doc = reopened.document().unwrap();
    assert_eq!(doc.mainline, vec![0, 1]);
    assert_eq!(
        doc.board(doc.selected).unwrap().stone(Point::new(5, 4)),
        Some(Color::Black)
    );
    assert_eq!(
        reopened.cached_analysis(&profile).unwrap()[&second].suggestions[0].point,
        Some(Point::new(5, 4))
    );
}
#[test]
fn suggestions_are_ranked_blue_clickable_and_specific_to_the_position() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = state(temp.path());
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.6,
            score_lead: 2.5,
            suggestions: suggestions(),
        },
    );
    let mut h = state.harness(vec2(1200.0, 1100.0));
    if let Some(path) = std::env::var_os("KATASTRO_BOARD_PREVIEW") {
        h.run();
        h.render().unwrap().save(path).unwrap();
    }
    let best = h.get_by_label("AI suggestion 1: D6").rect();
    assert!(
        has_circle(&h, best, |c| c.fill.b() > c.fill.r()
            && c.fill.b() > c.fill.g()),
        "the top candidate is not blue"
    );
    assert!(h.query_by_label("AI suggestion 2: E5").is_some());
    h.get_by_label("Play D6").click();
    h.run();
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(3, 3)),
        Some(Color::Black)
    );
    assert!(
        h.query_by_label("AI suggestion 1: D6").is_none(),
        "suggestions from the parent leaked into the new position"
    );
    h.get_by_label("Previous move").click();
    h.run();
    assert!(h.query_by_label("AI suggestion 1: D6").is_some());
    h.get_by_label("1  D6").click();
    h.run();
    assert_eq!(
        h.state().snapshot.document.as_ref().unwrap().nodes.len(),
        5,
        "playing a suggestion should reuse the recorded variation"
    );
}

fn quality_state(root: &Path, white: bool) -> State {
    let mut state = imported_state(
        root,
        if white {
            "(;SZ[9]PL[W];W[ec])"
        } else {
            "(;SZ[9];B[ec])"
        },
    );
    // Deliberately different root and best scores: colors compare alternatives,
    // while the existing numeric labels compare against the current position.
    let sign = if white { -1.0 } else { 1.0 };
    let losses = [0.0, 0.25, 1.0, 2.0, 8.0, 0.25, 8.0, 0.0, 0.5];
    let mut moves: Vec<_> = losses
        .into_iter()
        .enumerate()
        .map(|(x, loss)| katastro::SuggestedMove {
            point: Some(Point::new(x, 2)),
            visits: 32,
            winrate: Some(0.5),
            score_lead: Some(sign * (10.0 - loss)),
        })
        .collect();
    moves[5].visits = 1;
    moves[6].visits = 1;
    moves[7].score_lead = None;
    moves[7].winrate = None;
    moves[7].visits = 0;
    moves.push(katastro::SuggestedMove {
        point: None,
        visits: 32,
        winrate: Some(0.4),
        score_lead: Some(sign * -2.0),
    });
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 1024,
            winrate: 0.5,
            score_lead: sign * 2.0,
            suggestions: moves,
        },
    );
    state
}
fn candidate_fill(h: &Harness<'_, State>, label: &str) -> eframe::egui::Color32 {
    let rect = h
        .query_by_label(label)
        .expect("candidate marker is missing")
        .rect();
    h.output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            eframe::egui::Shape::Circle(c)
                if c.center.distance(rect.center()) < 0.1
                    && c.radius > rect.width() * 0.3
                    && c.fill.a() > 0 =>
            {
                Some(c.fill)
            }
            _ => None,
        })
        .expect("the candidate is not drawn as a filled circle")
}
fn candidate_button_color(h: &Harness<'_, State>, label: &str) -> eframe::egui::Color32 {
    let bounds = h.get_by_label(label).rect();
    h.output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            eframe::egui::Shape::Text(text)
                if bounds.contains(text.pos) && text.galley.text() == label =>
            {
                Some(text.galley.job.sections[0].format.color)
            }
            _ => None,
        })
        .expect("candidate button text was not painted")
}
#[test]
fn all_scored_candidates_are_visible_on_board_and_a_later_played_candidate_has_one_delta() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = quality_state(temp.path(), false).harness(vec2(1200.0, 1100.0));
    for (rank, column) in "ABCDEFGHJ".chars().enumerate() {
        if rank == 7 {
            assert!(
                h.query_by_label("AI suggestion 8: H7").is_none(),
                "an unscored preview should stay in the sidebar"
            );
            continue;
        }
        assert!(
            h.query_by_label(&format!("AI suggestion {}: {column}7", rank + 1))
                .is_some(),
            "the engine's candidate beyond rank five was dropped"
        );
    }
    let played = h.get_by_label("Next recorded move: Black E7").rect();
    assert_eq!(
        painted_text_in(&h, played),
        vec!["+0.0"],
        "the played fifth candidate needs one label"
    );
    if let Some(path) = std::env::var_os("KATASTRO_CANDIDATE_PREVIEW") {
        h.run();
        h.render().unwrap().save(path).unwrap();
    }
    // Move the played candidate beyond the previous five-move cap.
    h.state_mut()
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .suggestions
        .swap(4, 8);
    h.run();
    assert!(h.query_by_label("AI suggestion 9: E7").is_some());
    assert_eq!(
        painted_text_in(&h, played),
        vec!["+0.0"],
        "candidate/played overlap drew duplicate values"
    );
    h.get_by_label("Play H7").click();
    h.run();
    let id = h.state().review.document().unwrap().selected;
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(7, 2)),
        Some(Color::Black)
    );
    drop(h);
    let reopened = quality_state(temp.path(), false);
    assert_eq!(reopened.review.document().unwrap().selected, id);
    assert_eq!(reopened.review.document().unwrap().nodes.len(), 3);
}
#[test]
fn candidate_gradient_uses_mover_relative_loss_not_rank_or_root_delta() {
    for white in [false, true] {
        let temp = tempfile::TempDir::new().unwrap();
        let mut h = quality_state(temp.path(), white).harness(vec2(1200.0, 1100.0));
        let best = candidate_fill(&h, "AI suggestion 1: A7");
        assert!(best.b() > best.r() && best.b() > best.g());
        let good = candidate_fill(&h, "AI suggestion 2: B7");
        assert!(
            good.g() > good.r() && good.g() > good.b(),
            "a near-equal alternative should be green"
        );
        let yellow = candidate_fill(&h, "AI suggestion 3: C7");
        let orange = candidate_fill(&h, "AI suggestion 4: D7");
        let bad = candidate_fill(&h, "AI suggestion 5: E7");
        assert_ne!(yellow, good, "a full point loss is still painted green");
        assert_ne!(
            orange, yellow,
            "different losses have identical rank-only colors"
        );
        assert!(yellow.r() > yellow.b() && yellow.g() > yellow.b());
        assert!(orange.r() > orange.g() && orange.g() > orange.b());
        assert!(
            u16::from(bad.r()) > u16::from(bad.g()) * 2
                && u16::from(bad.r()) > u16::from(bad.b()) * 2,
            "an eight-point blunder is not red"
        );
        assert_eq!(
            painted_text_in(&h, h.get_by_label("AI suggestion 5: E7").rect()),
            vec!["+0.0"],
            "colors must improve without changing the requested current-position delta"
        );
        h.state_mut()
            .snapshot
            .values
            .get_mut(&0)
            .unwrap()
            .suggestions[2]
            .score_lead = Some(if white { -8.99 } else { 8.99 });
        h.run();
        let adjusted = candidate_fill(&h, "AI suggestion 3: C7");
        assert_ne!(
            adjusted, yellow,
            "the gradient does not respond to a small assessment refinement"
        );
        assert!(
            adjusted
                .to_array()
                .iter()
                .zip(yellow.to_array())
                .all(|(a, b)| a.abs_diff(b) < 5),
            "a tiny refinement caused a large color jump"
        );
    }
}
#[test]
fn low_visit_candidates_are_subdued_and_unknown_scores_are_neutral_until_refined() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = Harness::builder()
        .with_max_steps(60)
        .with_size(eframe::egui::vec2(1200.0, 1100.0))
        .build_ui_state(
            |ui, state: &mut State| state.render(ui),
            quality_state(temp.path(), false),
        );
    let reliable_good = candidate_fill(&h, "AI suggestion 2: B7");
    let weak_good = candidate_fill(&h, "AI suggestion 6: F7");
    let reliable_bad = candidate_fill(&h, "AI suggestion 5: E7");
    let weak_bad = candidate_fill(&h, "AI suggestion 7: G7");
    assert!(
        weak_good.a() < reliable_good.a(),
        "one visit has the same emphasis as a searched alternative"
    );
    assert!(weak_bad.a() < reliable_bad.a());
    assert!(
        weak_bad.r() > weak_bad.g() && weak_bad.r() > weak_bad.b(),
        "uncertainty must not turn bad moves green"
    );
    assert!(h.query_by_label("AI suggestion 8: H7").is_none());
    let viewport = h.get_by_label("AI candidate list").rect();
    h.event(eframe::egui::Event::PointerMoved(viewport.center()));
    h.event(eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -400.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    h.run();
    let unknown = candidate_button_color(&h, "8  H7");
    assert_eq!(
        unknown.r(),
        unknown.g(),
        "a policy preview is claiming evaluated strength"
    );
    assert_eq!(unknown.g(), unknown.b());
    h.state_mut()
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .suggestions[7]
        .score_lead = Some(-2.0);
    h.state_mut()
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .suggestions[7]
        .visits = 32;
    h.run();
    let refined = candidate_fill(&h, "AI suggestion 8: H7");
    assert!(u16::from(refined.r()) > u16::from(refined.g()) * 2);
    assert_eq!(
        painted_text_in(&h, h.get_by_label("AI suggestion 8: H7").rect()),
        vec!["-4.0"]
    );
}
#[test]
fn scarce_legal_choices_do_not_turn_bad_candidates_green_and_policy_best_is_neutral() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[2]AB[aa][ab]AW[ba]PL[W])");
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.1,
            score_lead: 10.0,
            suggestions: vec![
                katastro::SuggestedMove {
                    point: Some(Point::new(1, 1)),
                    visits: 32,
                    score_lead: Some(10.0),
                    winrate: Some(0.1),
                },
                katastro::SuggestedMove {
                    point: None,
                    visits: 32,
                    score_lead: Some(20.0),
                    winrate: Some(0.01),
                },
            ],
        },
    );
    let mut h = state.harness(vec2(1200.0, 1100.0));
    let pass = h.get_by_label("2  Pass");
    let bounds = pass.rect();
    let pass_text = h
        .output()
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            eframe::egui::Shape::Text(t)
                if bounds.contains(t.pos) && t.galley.text() == "2  Pass" =>
            {
                Some(t.galley.job.sections[0].format.color)
            }
            _ => None,
        })
        .unwrap();
    assert!(
        u16::from(pass_text.r()) > u16::from(pass_text.g()) * 2,
        "the poor alternative to the only board move was not colored by strength"
    );
    h.get_by_label("2  Pass").click();
    h.run();
    assert!(
        h.state()
            .review
            .document()
            .unwrap()
            .nodes
            .last()
            .unwrap()
            .played
            .unwrap()
            .point
            .is_none()
    );
    h.get_by_label("Previous move").click();
    h.run();
    let moves = &mut h
        .state_mut()
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .suggestions;
    moves.truncate(1);
    moves[0].visits = 0;
    moves[0].score_lead = None;
    moves[0].winrate = None;
    h.run();
    let unknown = candidate_button_color(&h, "1  B1");
    assert_eq!(unknown.r(), unknown.g());
    assert_eq!(unknown.g(), unknown.b());
    assert!(
        h.query_by_label("AI suggestion 1: B1").is_none(),
        "even the leading unscored preview should stay off the board"
    );
}
#[test]
fn uncapped_candidate_sidebar_scrolls_without_moving_charts_and_creates_persistent_moves() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = quality_state(temp.path(), false);
    state
        .snapshot
        .values
        .get_mut(&0)
        .unwrap()
        .suggestions
        .extend((0..9).map(|x| katastro::SuggestedMove {
            point: Some(Point::new(x, 4)),
            visits: 32,
            winrate: Some(0.5),
            score_lead: Some(9.75),
        }));
    let mut h = Harness::builder()
        .with_max_steps(60)
        .with_size(eframe::egui::vec2(1200.0, 1100.0))
        .build_ui_state(|ui, state: &mut State| state.render(ui), state);
    let score = h.get_by_label("Score lead chart").rect();
    let winrate = h.get_by_label("Winrate chart").rect();
    let viewport = h
        .query_by_label("AI candidate list")
        .expect("all-candidate list is absent")
        .rect();
    assert!(viewport.height() <= 148.0);
    h.event(eframe::egui::Event::PointerMoved(viewport.center()));
    h.event(eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -2000.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    h.run();
    assert_eq!(h.get_by_label("Score lead chart").rect(), score);
    assert_eq!(h.get_by_label("Winrate chart").rect(), winrate);
    let last = h.get_by_label("19  J5");
    assert!(
        viewport.contains_rect(last.rect()),
        "later candidates were not reachable in the list"
    );
    last.click();
    h.run();
    assert_eq!(
        h.state()
            .snapshot
            .board
            .as_ref()
            .unwrap()
            .stone(Point::new(8, 4)),
        Some(Color::Black)
    );
    let selected = h.state().review.document().unwrap().selected;
    drop(h);
    assert_eq!(
        quality_state(temp.path(), false)
            .review
            .document()
            .unwrap()
            .selected,
        selected
    );
}
#[test]
fn next_move_is_a_hollow_dotted_ring_with_the_recorded_stone_color() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut h = state(temp.path()).harness(vec2(1200.0, 1100.0));
    for (label, color) in [
        ("Next recorded move: Black C7", eframe::egui::Color32::BLACK),
        ("Next recorded move: White G3", eframe::egui::Color32::WHITE),
    ] {
        let ring = h.get_by_label(label).rect();
        let arcs = h.output().shapes.iter().filter(|s|matches!(&s.shape,eframe::egui::Shape::Path(p) if !p.closed && p.fill == eframe::egui::Color32::TRANSPARENT && p.stroke.color == eframe::egui::epaint::ColorMode::Solid(color) && p.points.iter().all(|p|ring.contains(*p)))).count();
        assert!(
            arcs >= 12,
            "next-move ring must have distinct unfilled dots/arcs"
        );
        assert!(!has_circle(&h, ring, |c| c.center.distance(ring.center())
            < 0.1
            && c.radius > ring.width() * 0.3
            && c.fill != eframe::egui::Color32::TRANSPARENT));
        h.key_press(eframe::egui::Key::ArrowRight);
        h.run();
    }
    h.key_press(eframe::egui::Key::ArrowRight);
    h.run();
    assert!(
        h.query_by_label("Next recorded move: Black C3").is_none(),
        "the end of the game has no next move"
    );
    h.get_by_label("Tree node 1").click();
    h.run();
    h.get_by_label("Play D6").click();
    h.run();
    h.get_by_label("Previous move").click();
    h.run();
    assert!(
        h.query_by_label("Next recorded move: White G3").is_some(),
        "adding a variation replaced the original next move"
    );
}
#[test]
fn player_colors_depth_and_navigation_legend_are_visible_without_arrow_glyphs() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[9]PB[Alice]PW[Bob];B[cc])");
    state.snapshot.running = true;
    state.snapshot.analysis_target = Some(1024);
    let mut h = state.harness(vec2(1200.0, 1100.0));
    for (label, white) in [("Black player: Alice", false), ("White player: Bob", true)] {
        let rect = h.get_by_label(label).rect();
        assert!(
            has_circle(&h, rect, |c| c.fill.a() == 255
                && (c.fill.r() > 200) == white
                && c.radius >= 5.0),
            "the player lacks a colored stone"
        );
    }
    assert!(
        h.query_by_label("Refining: 1024 visits per position")
            .is_some()
    );
    let arrows = h.get_by_label("Left / Right navigation arrows").rect();
    let lines = h.output().shapes.iter().filter(|s|matches!(&s.shape,eframe::egui::Shape::LineSegment { points, stroke } if stroke.color.a()>0 && points.iter().all(|p|arrows.contains(*p)))).count();
    assert!(
        lines >= 6,
        "arrow stems and heads must be painted, independent of fonts"
    );
    assert!(h.query_by_label("Left / Right: navigate moves").is_some());
    h.state_mut().snapshot.running = false;
    h.run();
    assert!(
        h.query_by_label("Paused: target 1024 visits per position")
            .is_some()
    );
}

#[test]
fn both_charts_fit_at_the_default_window_size_with_suggestions() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = state(temp.path());
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.6,
            score_lead: 2.5,
            suggestions: suggestions(),
        },
    );
    let h = state.harness(vec2(1200.0, 860.0));
    let controls = h.get_by_label("Previous move").rect();
    for label in ["Score lead chart", "Winrate chart"] {
        let chart = h
            .query_by_label(label)
            .expect("a chart is completely hidden by the suggestions list")
            .rect();
        assert!(
            chart.max.y < controls.min.y - 4.0,
            "{label} is cut off by the fixed navigation controls: {chart:?} {controls:?}"
        );
    }
}

fn painted_text_in(h: &Harness<'_, State>, bounds: eframe::egui::Rect) -> Vec<String> {
    h.output()
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            eframe::egui::Shape::Text(text) if bounds.contains(text.pos) => {
                Some(text.galley.text().to_owned())
            }
            _ => None,
        })
        .collect()
}
fn marker_radius(h: &Harness<'_, State>, bounds: eframe::egui::Rect, dotted: bool) -> f32 {
    h.output()
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            eframe::egui::Shape::Circle(circle)
                if !dotted && bounds.contains(circle.center) && circle.fill.a() == 255 =>
            {
                Some(circle.radius)
            }
            eframe::egui::Shape::Path(path)
                if dotted && !path.closed && path.points.iter().all(|p| bounds.contains(*p)) =>
            {
                path.points.first().map(|p| p.distance(bounds.center()))
            }
            _ => None,
        })
        .fold(0.0, f32::max)
}
#[test]
fn ai_and_recorded_markers_keep_equal_circles_when_the_recorded_score_is_pending() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = state(temp.path());
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.5,
            score_lead: 2.5,
            suggestions: suggestions(),
        },
    );
    let h = state.harness(vec2(1200.0, 860.0));
    let suggested = h.get_by_label("AI suggestion 1: D6").rect();
    let played = h.get_by_label("Next recorded move: Black C7").rect();
    assert!(
        (marker_radius(&h, suggested, false) - marker_radius(&h, played, true)).abs() < 0.01,
        "candidate and recorded move circles have different sizes"
    );
    for (bounds, expected) in [(suggested, "+0.0"), (played, "--")] {
        assert!(
            painted_text_in(&h, bounds).contains(&expected.to_string()),
            "missing score must have a placeholder, not a rank or a fabricated zero"
        );
    }
}

fn evaluated_state(root: &Path, white: bool) -> State {
    let mut state = imported_state(
        root,
        if white {
            "(;SZ[9]PL[W];W[cc])"
        } else {
            "(;SZ[9];B[cc])"
        },
    );
    let mut moves = suggestions();
    moves[0].score_lead = Some(if white { 1.2 } else { 3.7 });
    moves[1].score_lead = Some(if white { 4.0 } else { 1.0 });
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.6,
            score_lead: 2.5,
            suggestions: moves,
        },
    );
    state.snapshot.values.insert(
        1,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            winrate: 0.4,
            score_lead: if white { 4.5 } else { 0.0 },
            suggestions: vec![],
        },
    );
    state
}
#[test]
fn move_circles_compare_signed_score_changes_for_black_and_white() {
    for white in [false, true] {
        let temp = tempfile::TempDir::new().unwrap();
        let h = evaluated_state(temp.path(), white).harness(vec2(1200.0, 860.0));
        for (label, expected) in [
            ("AI suggestion 1: D6", if white { "+1.3" } else { "+1.2" }),
            ("AI suggestion 2: E5", "-1.5"),
            (
                if white {
                    "Next recorded move: White C7"
                } else {
                    "Next recorded move: Black C7"
                },
                if white { "-2.0" } else { "-2.5" },
            ),
        ] {
            let rect = h.get_by_label(label).rect();
            assert_eq!(
                painted_text_in(&h, rect),
                vec![expected],
                "{label} should show its point change from the mover's perspective"
            );
        }
    }
}
#[test]
fn a_played_ai_candidate_has_one_label_and_uses_the_same_search_estimate() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[9];B[dd])");
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 1024,
            winrate: 0.6,
            score_lead: 2.5,
            suggestions: suggestions(),
        },
    );
    // An older child search must not give a different label to the very same candidate.
    state.snapshot.values.insert(
        1,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            winrate: 0.5,
            score_lead: -20.0,
            suggestions: vec![],
        },
    );
    let mut h = state.harness(vec2(1200.0, 860.0));
    let suggested = h.get_by_label("AI suggestion 1: D6").rect();
    let played = h.get_by_label("Next recorded move: Black D6").rect();
    assert_eq!(
        painted_text_in(&h, played),
        vec!["+0.0"],
        "the same move needs one consistent score label"
    );
    assert!(
        has_circle(&h, suggested, |c| c.fill.b() > c.fill.r()
            && c.fill.b() > c.fill.g()),
        "the best move must remain blue when it was also played"
    );
    h.get_by_label("Play D6").click();
    h.run();
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().selected, 1);
    assert_eq!(h.state().snapshot.document.as_ref().unwrap().nodes.len(), 2);
}
#[test]
fn recorded_delta_refines_and_survives_cache_reopen_without_an_engine() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = evaluated_state(temp.path(), false);
    let profile = katastro::EngineProfile {
        model_sha256: "model".into(),
        engine_sha256: "engine".into(),
        settings_digest: "black".into(),
    };
    for (node, value) in &state.snapshot.values {
        let key = state.review.analysis_key(*node, &profile).unwrap();
        state.review.store_analysis(&key, value).unwrap();
    }
    let mut h = state.harness(vec2(1200.0, 860.0));
    let ring = h.get_by_label("Next recorded move: Black C7").rect();
    assert_eq!(painted_text_in(&h, ring), vec!["-2.5"]);
    h.state_mut()
        .snapshot
        .values
        .get_mut(&1)
        .unwrap()
        .score_lead = 1.5;
    h.state_mut().snapshot.values.get_mut(&1).unwrap().visits = 1024;
    h.run();
    assert_eq!(painted_text_in(&h, ring), vec!["-1.0"]);
    let key = h.state().review.analysis_key(1, &profile).unwrap();
    let value = h.state().snapshot.values[&1].clone();
    h.state_mut().review.store_analysis(&key, &value).unwrap();
    drop(h);
    let mut reopened = imported_state(temp.path(), "(;SZ[9];B[cc])");
    reopened.snapshot.values = reopened.review.cached_analysis(&profile).unwrap();
    let h = reopened.harness(vec2(1200.0, 860.0));
    let ring = h.get_by_label("Next recorded move: Black C7").rect();
    assert_eq!(painted_text_in(&h, ring), vec!["-1.0"]);
    assert_eq!(
        painted_text_in(&h, h.get_by_label("AI suggestion 1: D6").rect()),
        vec!["+1.2"]
    );
}

#[test]
fn delta_labels_fit_inside_equal_circles_on_a_19_by_19_board() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut state = imported_state(temp.path(), "(;SZ[19];B[cc])");
    let mut moves = suggestions();
    moves[0].score_lead = Some(100.5);
    moves[1].score_lead = Some(-107.5);
    state.snapshot.values.insert(
        0,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 256,
            winrate: 0.5,
            score_lead: 2.5,
            suggestions: moves,
        },
    );
    state.snapshot.values.insert(
        1,
        katastro::Analysis {
            ownership: vec![],
            ownership_visits: 0,
            visits: 64,
            winrate: 0.5,
            score_lead: 0.0,
            suggestions: vec![],
        },
    );
    let h = state.harness(vec2(900.0, 680.0));
    for (label, expected) in [
        ("AI suggestion 1: D16", "+98.0"),
        ("AI suggestion 2: E15", "-110.0"),
        ("Next recorded move: Black C17", "-2.5"),
    ] {
        let bounds = h.get_by_label(label).rect();
        assert_eq!(painted_text_in(&h, bounds), vec![expected]);
        for shape in &h.output().shapes {
            if let eframe::egui::Shape::Text(text) = &shape.shape
                && bounds.contains(text.pos)
            {
                let text_rect = text.galley.rect.translate(text.pos.to_vec2());
                assert!(
                    bounds.contains_rect(text_rect),
                    "score label spills outside its circle: {text_rect:?} {bounds:?}"
                );
            }
        }
    }
}

fn tree_caption_bounds(h: &Harness<'_, State>, id: usize, caption: &str) -> eframe::egui::Rect {
    let hit = h.get_by_label(&format!("Tree node {id}")).rect();
    let text = h
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            eframe::egui::Shape::Text(text)
                if text.galley.text() == caption && hit.contains(text.pos) =>
            {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing visible {caption:?} on tree node {id}"));
    assert!(
        hit.contains_rect(text),
        "part of {caption} is outside its target"
    );
    assert!(
        h.get_by_label("Timeline viewport")
            .rect()
            .contains_rect(text)
    );
    text
}

#[test]
fn labeled_tree_coordinates_select_alternatives_and_pass() {
    use egui_kittest::kittest::NodeT;
    let temp = tempfile::TempDir::new().unwrap();
    let sgf = "(;SZ[19];B[pd](;W[dp];B[];W[pp];B[dd])(;W[jj](;B[qn];W[nq])(;B[mk])))";
    let mut h = imported_state(temp.path(), sgf).harness(vec2(1200.0, 860.0));
    for (id, caption, number, point) in [
        (2, "D4", "2", Some(Point::new(3, 15))),
        (6, "K10", "2", Some(Point::new(9, 9))),
        (3, "Pass", "3", None),
    ] {
        let label = tree_caption_bounds(&h, id, caption);
        let stone_number = tree_caption_bounds(&h, id, number);
        assert!(
            stone_number.bottom() < label.top(),
            "the caption covers the move number"
        );
        let description = h
            .get_by_label(&format!("Tree node {id}"))
            .accesskit_node()
            .description()
            .unwrap_or_default();
        for detail in [if id == 3 { "Black" } else { "White" }, number, caption] {
            assert!(
                description.contains(detail),
                "missing {detail} in {description:?}"
            );
        }
        click_at(&mut h, label.center());
        let doc = h.state().review.document().unwrap();
        assert_eq!(doc.selected, id);
        let board = h.state().snapshot.board.as_ref().unwrap();
        if let Some(point) = point {
            assert_eq!(board.stone(point), Some(Color::White));
        } else {
            assert_eq!(board.next, Color::White);
            assert_eq!(board.stone(Point::new(9, 9)), None);
        }
        let hit = h.get_by_label(&format!("Tree node {id}")).rect();
        assert!(
            has_circle(&h, hit, |c| c.fill.a() == 0
                && c.stroke.color.g() > c.stroke.color.r().saturating_add(40)),
            "the selected stone lacks a visible outline"
        );
    }

    let start = h.get_by_label("Tree node 0").rect();
    let first = h.get_by_label("Tree node 1").rect();
    let played = h.get_by_label("Tree node 2").rect();
    let alternative = h.get_by_label("Tree node 6").rect();
    assert!(
        first.center().x - start.center().x <= 38.0,
        "a narrow sidebar loses columns"
    );
    assert!(
        alternative.center().y - played.center().y <= 39.0,
        "the first fork is too far from its parent"
    );
    assert!(!first.intersects(start) && !played.intersects(alternative));
}

#[test]
fn labeled_tree_distinguishes_start_setup_notes_and_played_root_moves() {
    let temp = tempfile::TempDir::new().unwrap();
    for (sgf, expected) in [
        (
            "(;SZ[9];AB[aa];C[Diagram];B[bb])",
            vec![vec!["Start"], vec!["Setup"], vec!["Note"], vec!["1", "B8"]],
        ),
        (
            "(;SZ[9]B[hh];W[])",
            vec![vec!["1", "H2"], vec!["2", "Pass"]],
        ),
    ] {
        let h = imported_state(temp.path(), sgf).harness(vec2(900.0, 680.0));
        for (id, captions) in expected.into_iter().enumerate() {
            let hit = h.get_by_label(&format!("Tree node {id}")).rect();
            assert_eq!(painted_text_in(&h, hit), captions);
        }
    }
}

#[test]
fn labeled_tree_keeps_three_digit_moves_and_edge_coordinates_readable_after_scrolling() {
    let temp = tempfile::TempDir::new().unwrap();
    let sgf = format!("(;SZ[19]B[pd]{};W[sa])", ";W[];B[]".repeat(59));
    let mut state = imported_state(temp.path(), &sgf);
    state.review.select(119).unwrap();
    state.sync();
    let h = state.harness(vec2(900.0, 680.0));
    let caption = tree_caption_bounds(&h, 119, "T19");
    let number = tree_caption_bounds(&h, 119, "120");
    let hit = h.get_by_label("Tree node 119").rect();
    assert!(has_circle(&h, hit, |c| c.fill.a() > 0
        && (number.center() - c.center).length() < 1.5
        && number.width() <= 2.0 * c.radius - 1.0));
    assert!(number.bottom() < caption.top());
}
