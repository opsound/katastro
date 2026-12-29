# Architecture and integration test plan

The MVP implements a framework-independent Rust application layer behind an egui/eframe shell. It owns the SGF document, Go rules, original main line, user variations, analysis scheduler, and persistence. The GUI translates input into application commands and renders returned state. The sections below retain the architecture and acceptance plan; [validation.md](validation.md) records what was delivered and measured.

The current implementation continuously increases analysis targets after 1, 8, and 64 visits (256, 1024, and onward), refines saved variations as well as the original game, keys saved documents by semantic content without a path-alias table, and discards replies to canceled turns after removing their active ID/turn mappings. Cancellation acknowledgments never count as analysis results. Setup edits after the root remain reviewable, but analysis after them is unavailable. Selected-position candidates appear on the board (best in blue) and in the detail panel, while a hollow dotted ring previews the next recorded move. Both share one circle radius and show score deltas from the current position in the moving player's perspective. A matching candidate supplies the played move's estimate; otherwise its child-position result supplies it. Missing estimates remain unknown; the original game's chart stays fixed. Native open/export dialogs, keyboard shortcuts, drag-and-drop, and a locally signed `.app` bundle are implemented. The Engine pane controls review depth and search concurrency. AppKit menus, Finder SGF association, and UI frame-time measurements remain future work.

## Components

```mermaid
flowchart LR
    UI[macOS Rust UI] --> App[Review application]
    App --> Tree[SGF and legal game tree]
    App --> Store[Persistent review store]
    App --> Cache[Analysis cache]
    App --> Scheduler[Analysis scheduler]
    Scheduler --> Engine[KataGo analysis process]
    Engine --> Scheduler
    Scheduler --> App
```

Start with one application library and one desktop binary. Separate modules for game rules, SGF, tree layout, protocol, scheduler, and storage are enough initially; introduce workspace crates when they improve dependency boundaries. Proposed dependencies are `serde`/`serde_json`, `rusqlite`, a cryptographic content hash, `eframe`, compatible `egui_plot`, and `egui_kittest` for tests. Evaluate Rust SGF and Go-rule libraries against the fixtures before choosing them. Pin a mutually compatible dependency set and commit `Cargo.lock` when the Rust application is created.

Engine readers, the writer queue, and database work run outside the UI thread. The app receives typed events. Coalesce intermediate updates and request a redraw after meaningful changes; preserve final results and database commits. Bound outstanding requests rather than enqueueing unbounded deep searches.

Current module ownership:

| Area | Modules |
| --- | --- |
| Document/tree and coordinates | `game.rs` |
| Go rules and shared connected-chain traversal | `game/board.rs` |
| SGF decoding, normalization, and export | `game/sgf.rs` |
| Analysis values, position identities, protocol decoding | `analysis.rs`, `analysis/protocol.rs` |
| User documents/settings and validated analysis persistence | `review.rs`, `review/cache.rs` |
| Review scheduling and worker coordination | `scheduler.rs`, `worker.rs`, `worker/discovery.rs` |
| Training lifecycle, discovery, requests, grading, and revealed reviews | `training.rs`, `training/{catalog,queue,grading,reveal}.rs` |
| Archive commands, storage, synchronization, and protocols | `archive.rs`, `archive/{storage,sync,remote,http,pandanet,fox,ogs}.rs` |
| Desktop orchestration, library coordination, engine drafts, training/review transitions | `desktop.rs`, `desktop/{library,settings,training}.rs` |
| Snapshot delivery and repaint notification | `updates.rs` |

Training shares the review database connection; its attempts remain separate from evictable analysis. The review worker keeps one unread snapshot. Later updates replace it until the UI reads it, when the next publication can request another repaint. Engine replies still go through the scheduler and cache while the window is idle. Archive startup and later commands use the same dispatch loop, including cancellation checks. The review worker's driver preserves command ordering and publication cadence while delegating engine events, refinement, and training preparation to separate methods.

The desktop library component owns each archive client, its latest snapshot, and its local folder. It routes server/command pairs together and translates library interactions into the same application actions as the main review UI. Engine-setting drafts live with their controls, and training progress snapshots share one constructor. Archive views own password zeroization through the password value's type.

OGS, Fox, and Pandanet share HTTP construction, response size/status handling, and sanitized network errors. Cookie behavior and URL/redirect policy remain explicit per provider: only Pandanet stores cookies or follows its validated redirects. These helpers do not perform I/O on the UI thread.

## Desktop layout

The left side contains only the board, centered at the largest square size that fits its full-height area. There is no application header or footer across it. The resizable right column starts with Games, Train, and Play AI in one navigation row. Below it are file actions, engine settings, player names with colored stones, and the adjacent AI moves and Group strength toggles at the top. A resizable, independently scrolling variation tree stays visible above the status line. Its header shows the selected move number, previous and next chevrons, and a menu for jumping to either end of the imported game or playing a pass. Analysis charts, candidates, comments, and keyboard shortcuts scroll between the fixed sections. Both charts fit above the tree header at the default window size.

Reserve the group legend's height as ownership arrives, keeping the analysis controls steady. Long player names and status messages truncate within the column and expose their full text on hover. Resizing and scrolling retain the board toggles and review selection; moving controls does not change background analysis or persistence.

## SGF import and the variation tree

For Fox SGFs identified by a root `AP[foxwq]` (including a version suffix or duplicate AP entries), import converts the komi encodings that KataGo's own importer recognizes, under any rules: `175` becomes `3.5`, `225`/`450` become `4.5`, `275`/`550` become `5.5`, `325`/`650` become `6.5`, `350`/`700` become `7`, and `375`/`750` become `7.5`. Already standard values, explicit zero, and other applications retain their komi. Export writes the normalized value without editing the source file. If normalization changes a source identity, reopening can recover a saved review under its old komi identity, retaining selection and variations while saving subsequent changes under the corrected identity. Analysis uses the corrected position key, so estimates calculated with the old komi cannot populate the chart.

Preserve the SGF node tree and properties. A document has stable node IDs, parent IDs, ordered children, move/setup data, and explicit provenance. Store an immutable list of the originally imported main-line IDs, following the SGF's first-child line at import. Comments and setup nodes do not necessarily correspond one-to-one with moves; maintain the mapping from node IDs to KataGo move-prefix lengths.

The document's shared continuation lookup prefers the frozen imported successor, then the first child of a variation. Navigation, recorded-move previews, chart continuation, and SGF export use that lookup. The tree lays out the frozen list directly so the played row ends at the imported endpoint. New Zealand and AGA use situational superko: repetition includes the next player; New Zealand permits multi-stone suicide.

For a legal user move, find an identical existing child or append a variation and select it. Preserve the original main line even when the new move is better or selected. Playing the existing continuation should select it without producing duplicate branches. Reject illegal moves before mutating the tree. Handle captures, suicide according to rules, ko/superko, pass, handicap setup, and side to move. Never silently turn setup edits into a fabricated move history. Preserve unusual SGF setup changes; explicitly handle their analysis boundary or report unsupported analysis at that node while keeping the document intact.

The horizontal tree uses SGF node depth for columns. The frozen main line occupies row zero. Each variation’s first-child continuation runs straight across the closest available row below its parent and the lines above it. The layout considers the full column span of that continuation. Disjoint forks can share a row, and alternatives at the same fork retain sibling order. Per-column row bounds keep the layout independent of the renderer and of the current selection.

Forks descend between columns, sharing a stem when they have the same parent. A gold line connects a selected variation node to the point where its path leaves the played game. Stones show the move number and carry a clickable coordinate or pass label. Setup and annotation nodes occupy their own columns. The tree reveals the selected node on navigation and allows manual panning between selections. Up/Down selects the nearest occupied row in the current column.

The layout must express this structure:

```text
root ── B1 ── W2 ── B3 ── W4       original game at the top
              └── B3a ── W4a
                    └── W4b ── B5b
```

The game's chart remains tied to its original played moves. A variation may add a separate selected-path series or panel; selecting it must not substitute its values into the original game curve. Chart selection, board selection, and tree selection share node identity. Store score in points and winrate in [0, 1], both from Black's perspective; the UI formats percentages and labels the perspective.

## Durable review data and evictable analysis

Use separate SQLite stores:

- `~/Library/Application Support/Katastro/reviews.sqlite` stores imported document data, original main-line IDs, user branches, ordering, and selection. It is user data and must survive cache eviction.
- `~/Library/Caches/Katastro/analysis.sqlite` stores analysis that can be recomputed. Use transactions and an appropriate schema version; consider WAL for background reads and writes.

Bind source files to persisted documents using content fingerprints and remembered path aliases, with a canonical semantic fingerprint to tolerate metadata-only changes. Preserve separate document versions when game content changes instead of merging unrelated trees. Cache sharing does not imply merging review documents. Autosave accepted variations transactionally and support SGF export with all branches; export must not silently overwrite the source file.

For analysis, hash a canonical position request containing board dimensions, initial stones, initial player, relevant move history through the requested turn, normalized rules, komi, and every evaluation-affecting setting. Include setup/ko history semantics. Partition results by the contents of the model and engine files and by relevant numerical/backend settings. Output perspective is fixed and included in the compatibility contract. Do not use KataGo `thisHash`/`symHash` alone: they do not represent all relevant superko history and analysis settings.

Request IDs, priorities, report intervals, requested visit caps, and file paths do not define position identity. Store budgets and actual completed visits as metadata, allowing deeper results to satisfy a shallower request. Treat optional result fields as capabilities: a cached chart estimate remains usable when it lacks ownership or candidate detail. The current implementation can backfill a missing ownership map with a bounded selected-position request without invalidating or downgrading the deeper chart cache.

Cache keys are 128-bit xxh3 fingerprints. A root key covers the engine profile, board size, rules, komi and setup, and each later key hashes its parent's key with the next move, so one walk identifies a whole review tree. A lookup does not compare the stored position, which is why the key is 128 bits wide. Positions after a mid-game setup edit have no key and are never sent to KataGo. SHA-256 remains where an identifier is already stored with user data (saved reviews, training attempts, downloaded originals) and for the published checksum of the HumanSL model.

The analysis database is disposable. Its `user_version` names the layout and key format; a different version is dropped and recreated on open instead of being migrated. An unreadable row counts as missing. Raise the version whenever either format changes.

Scheduling and persistence share the position's cache-key calculation. Export checks the source file's device/inode identity on macOS, including hard-link and symbolic-link aliases, before writing. Snapshot publication and UI wake notifications share one path, including storage initialization failures.

Persist completed review and training evaluations at 64 actual root visits or deeper. Library statistics also retain completed 8-visit point estimates as rows with a score but no complete result. Preview scores can supply provisional classifications across restarts. Deeper evaluations supersede them. Streamed estimates stay in memory. For comparable results from one profile, keep the highest actual root visit count; use a stable freshness rule for ties. A late shallow response must not overwrite a deeper row. Validate all result values and preserve payload provenance. Visits measure search effort, not correctness, and visits from independent searches must not be added together.

Opening an SGF first restores the document and compatible cached estimates, including partial game coverage, before engine startup. Schedule only missing coverage and desired refinement. An unavailable engine must not prevent viewing saved reviews and cached analysis. If rules are absent, use a visible, persisted default and partition the cache accordingly; the benchmark's Chinese-rules assumption is not evidence of the files' intended rules.

## Progressive analysis and interruptions

1. Show cached chart points immediately and leave other points missing.
2. Submit missing main-line turns at a one-visit budget, disabling ownership but requesting policy output for this coverage pass, so positions with no searched children still show ranked policy previews without fabricated move evaluations. Include position zero and the position after every played move.
3. Apply replies individually using `(request_id, turn_number)` and the captured node mapping. Results can arrive out of order. Make coverage visible before starting broad deeper work.
4. After cheap coverage completes or positions have terminal errors, keep up to the configured number of independent position searches in flight (eight by default), sharing the engine's configured position-worker count. Batch compatible original-line positions into shared queries, but count unfinished turns rather than queries: refill available slots after each completed position instead of waiting for the batch. Choose the lowest unmet visit tier (1, 8, 64, then fourfold increases) among positions without an active request; favor the original line over variations at the same tier. A slow position does not prevent other positions from reaching 64 visits. Finish that first reusable pass before admitting background work above 64 visits; later tiers can overlap. Request root ownership on refinement passes, and keep previous estimates visible until a deeper compatible result arrives.
5. Give the selected position and newly played variation a fast analysis request ahead of queued background work. Include ownership in interactive one-visit requests. If a selected cached chart is deep but lacks ownership, first request 64 visits for a bounded group estimate and retain the chart unchanged; stream maps without waiting for their visits to reach the chart's depth. Retain unrelated deeper background searches when selection changes. Supersede earlier foreground work and the newly selected turn of a background query. For a selection below 64 visits, also retire cheap background searches targeting at most eight visits. Retain deeper peers; if all configured slots remain occupied, cancel one background turn to make room. Use KataGo’s `turnNumbers` cancellation field so other turns of a shared query survive. KataGo priority does not preempt running searches. Existing unrelated searches can finish. While a foreground request targets at most 64 visits, defer replacement background work; this reduces competition for the first useful refinement without repeatedly canceling peers. Afterward, all configured slots can serve refinement, including deeper foreground work. Preserve the initial one-visit coverage pass even during navigation.

`EngineConfig.analysis` stores an optional review visit limit, parallel positions, threads per position, and optional minutes away before searches rest. `desktop/settings.rs` edits a draft; the worker validates and saves it before stopping existing work. The scheduler adds an exact final tier for limits between the usual budgets and honors it for selection and variations. The engine's position workers and GPU batch size follow the chosen capacity; training and idle preparation share that capacity while retaining their own visit budgets. Default deserialization preserves existing settings files. Effort/concurrency changes do not change the cache's evaluation semantics, so the historical default profile identity remains compatible. See [engine settings](engine-settings.md) for ranges, tradeoffs, and explicit checks.

The desktop tells the worker when the window lost focus, or that it has it back. The worker compares that time with the limit on every pass, so resting needs no repaint and tests can supply any departure time. Resting ends the review and library searches, holds library work that a sync adds, and records whether a review was interrupted. Only an interrupted review restarts on return; an explicit pause clears that record. The desktop reads focus in `App::logic` from the viewport, because a hidden window runs no egui pass and its other input is out of date.

Use one warm `katago analysis` process and newline-delimited JSON. Each request captures document generation, a unique request ID, turn-to-node mapping, and immutable cache identities. On document switch or branch reset, invalidate display ownership before cancellation. A cancellation acknowledgment contains no analysis. Remove canceled turns or requests from active scheduling immediately and ignore their later partial/final/`noResults` replies, so they cannot hold the newest selection's request slot. Supersede interactive requests even at one visit, while preserving the original-game one-visit coverage pass. Active uncanceled queries remain pending until their final `isDuringSearch = false` replies or process death. `noResults` replies contain no usable chart estimate. Do not treat warning/action replies as analysis.

When an old response remains valid for its captured position, it may still update that cache row, but it must not update the selected document or a newly assigned node. Drain stderr separately to prevent subprocess pipe deadlock. Handle EOF, malformed output, engine errors, and restarts with explicit state; cached chart data and saved branches remain usable.

Refinement replaces a position's estimate; it need not converge monotonically in points or winrate. Show provisional status or visit depth so a changing curve is understandable. Model loading and first inference can be much slower than a warm coverage pass; measure both and keep the app responsive throughout.

## Group strength display

A session-local, default-off toggle controls a board overlay without changing review data. Keep the Black-perspective ownership array alongside the position's score, winrate, suggestions, and actual visits. Root arrays are row-major from the upper-left intersection; require the board's exact number of entries and finite values in [-1, 1]. Only completed ownership results at 64 visits or above are cached. Ownership records its actual visits independently of the chart; missing metadata on a legacy map infers its original root visits. Merge the highest chart depth and highest ownership depth under one SQLite write transaction. Return original protocol results from scheduling for final-result persistence, since combined display state can contain partial estimates. Cheap maps carried with a deep chart are stripped before persistence. Legacy rows default to missing ownership rather than neutral ownership.

The overlay partitions occupied intersections into strictly orthogonally connected chains of the same color. Average ownership over each chain and invert the sign for White: above +0.5 means likely survival, below -0.5 means likely capture, and the middle band is unsettled. Preserve the original Black/White stone fills and draw only exposed chain boundaries; retain normal board input and current/next-move markers. Greater magnitude closes outline gaps. Magnitude is decisiveness of expected ownership, not a calibrated probability or a proof of life and death. Ko and seki can have neutral ownership. Empty intersections receive no group marks. Opaque 1–2 point inner stone rings show identical status colors on either stone color; narrow 1.5-point colored boundaries and 3.2-point dark halos keep both solid and dashed orange/red outlines visible on the warm board. Draw only the selected position's map and keep a fixed-height legend or pending indicator, so late results do not move the board. A separate default-on AI moves toggle sits beside Group strength and controls only the candidate circles and their board labels. It retains its UI state through navigation and incoming snapshots, dispatches no worker commands, and preserves sidebar suggestions, group markers, and the recorded move ring and score. When a recorded move overlaps a hidden candidate, paint its score once inside the hollow ring. Show the ownership depth rather than the chart depth, marking fewer than 64 visits as a quick estimate.

## Tests that demonstrate user benefit

Write each integration test before its production behavior. Exercise application commands, real parsing, and real temporary databases together; use a fake subprocess for controlled engine ordering. The regression column is a required counterfactual: breaking that behavior must fail the test.

| Test scenario | Observable benefit to assert | Regression it must detect |
| --- | --- | --- |
| Import and navigate SGF | Selected board matches played moves, setup stones, captures, and side to move; escaped comments and existing branches survive export/reimport | Parser flattens variations or board replay loses setup/captures |
| Play from an earlier position, save, construct a new application, reopen source | Original continuation and every user branch retain identity, order, and moves; source SGF bytes unchanged | Branch exists only in memory or replaces the source continuation |
| Play the same continuation twice | Select existing node and preserve one child for that move | Duplicate branch creation |
| Reject an illegal variation | Tree, selected position, and persisted review remain unchanged | Illegal move partially mutates the document |
| Reopen with a populated analysis cache | Cached chart appears with the fake engine unavailable; no coverage request is issued for satisfied positions | Cache ignored, keyed only by path, or read after waiting for the engine |
| Same content at a renamed path; different content at the old path | Compatible positions reuse results; changed positions miss | Path used as analysis identity |
| Change komi, rules, model, setup, side to move, or relevant history one at a time | Each semantic change causes a cache miss or an explicitly different profile | Different evaluations collide in the cache |
| Only some positions are cached | Cached points stay visible and requests target missing turns | Whole game unnecessarily reanalyzed |
| Cheap results complete while refinement is held behind a barrier | Original-game chart has N+1 points before deeper work completes; selected-position input still works | Scheduler deepens a few moves before covering the game or blocks interaction |
| Send deeper results followed by late shallow results | Chart and disk retain the deeper result after reopening | Last-writer-wins downgrades analysis |
| Return odd/even turns in reverse order, including valid zeros | Chart matches positions and stays in Black's perspective; zero values are present | Append-order chart, alternating perspective, or truthiness drops zero |
| Switch games during search and release delayed old replies | New game and its tree remain correct; old replies use their captured cache identities | Stale response updates the wrong game |
| Termination produces acknowledgment, partial result, then final/noResults | Query lifecycle completes correctly; noResults creates no chart point | Cancellation acknowledgment mistaken for final analysis |
| Select a nested variation by UI input | Board and tree select that exact node; original main line stays on row zero, every edge goes right, node hit regions do not overlap | Canvas input does nothing or child ordering displaces the played game |
| Evict analysis cache, then reopen | User branches survive and missing evaluations are scheduled again | Review data stored only in the disposable cache |
| Engine crashes while refining | Cached values remain visible, variation input and persistence work, and a restart has fresh request identity | Engine failure freezes UI or corrupts review state |

Add focused unit/property tests only where they strengthen coverage, particularly legality, SGF escaping, and layout invariants. UI tests must use actual input and semantic targets through `egui_kittest`; screenshots supplement outcome assertions. Test real engine transport separately with a small fixture to verify returned turn IDs, values, streaming, and cancellation. Those checks must be explicitly runnable when the engine/model prerequisites exist, and their absence must be reported.

## Performance evidence and delivery order

Routine integration tests enforce ordering with barriers and a controllable clock. Opt-in real-engine worker checks measure initial estimates, chart coverage, cached reopening, completed refinement, and selected-position response. UI frame-time measurements remain future work. Use a fixed corpus and engine/model/configuration, multiple repetitions, and compare against a defined baseline. Define acceptable relative regressions after obtaining a stable app baseline; the engine-only timings are not app latency guarantees.

Implement these slices in order, each through a red and green integration-test cycle:

1. SGF import, legal play, persistent variations, and SGF round-trip.
2. Canonical analysis identity, transactional cache persistence, and reopen without an engine.
3. Real subprocess protocol plus deterministic fake-process integration tests.
4. Coverage-first scheduling, progressive refinement, interruption, and stale-result handling.
5. Native window with board, fixed original-game chart, and horizontal variation tree; UI interactions tested against the same application layer.
6. Release-mode corpus measurements, macOS file/menu/keyboard integration, and app packaging checks.

The first implementation deliverable is a failing behavioral integration test for import, variation creation, and save/reopen, followed by the minimum production implementation. No production feature is complete without its corroborating test and counterfactual failure evidence.


## Implementation organization

The desktop rendering entry point is `ui::render`. Its private `board`, `charts`, `sidebar`, and `tree` modules own their respective controls and painting; shared caption styling and candidate colors stay in `ui`. `ui::chart_points` remains a public re-export, and chart series share one assessment conversion so missing values and numeric zero remain distinct. The game-library table owns its row rendering separately from table sizing, sorting, and scrolling.

`Review` owns the review database connection privately. Engine configuration and analysis profiles use the same typed JSON settings accessors; the worker sends review commands without issuing SQL. Setting keys and on-disk formats are unchanged.

## Game archive sync

`archive::Service` owns the archive transport, SQLite sync index, and incremental download policy independently of egui. `archive::Client` runs it on a dedicated thread with a supplied clock and cancellation tokens. The desktop receives snapshots and opens chosen local paths through the existing review worker. Network requests, Keychain access, parsing, and sync database operations stay off the UI thread. Closing cancels queued/current work without changing the saved automatic-sync preference; an in-flight HTTP request has a bounded timeout.

Original SGFs live in per-server folders (`OGS`, `Fox`, and `Pandanet`) under Application Support/Katastro, outside the evictable analysis cache. Within each account, OGS identifies a game by its numeric game ID, Fox by its `chessid`, and Pandanet by a hash of its `v1` and `v2` record identifiers. A known ID with an existing file is skipped without re-hashing its contents. Missing files can be fetched when their pages are scanned. A validated download is atomically published without overwriting an existing original, then indexed; a crash between these steps can safely recover on retry. Reviews and analysis retain their existing, separate identities and stores.

Initial sync, changed history scope, outstanding failed downloads, and daily sweeps scan the chosen recent range. Other checks stop at the first completely known page. The default cap is 200 records; lowering it never deletes files. Two bounded transfers run concurrently, with individual failures persisted for retry; a server 429/503 stops the cycle. Scheduled checks run every 15 minutes while the app is open. Manual sync is available even when automatic checks are paused. A completed Pandanet archive check is required before saving a newly entered login to Keychain; only username and preferences enter the sync database. Fox and OGS read public records using a username alone. OGS resolves the player ID, pages through the player’s finished games by completion time, and fetches each original by game ID. All three providers share the storage and scheduling implementation. The original `pandanet` public API remains an alias. [OGS API schema](https://online-go.com/api-docs/schema/) · [Fox protocol and verification](fox-sync.md)

The Games toolbar action opens a searchable table, initially newest first, with date, player, winner, win-condition, and server columns. A server filter narrows the shared table to OGS, Fox, or Pandanet games. Ranks appear inline beside names, and player columns sort by name. Each header toggles sorting; point margins use numeric ordering. A small vector trophy before the date marks wins by the synced account, matching the winner color to that account’s player name; losses and unknown outcomes remain unmarked. The table consumes the window’s available height rather than applying a fixed body-height cap. Display values derive from already indexed archive metadata, preserving unrecognized result text. Resizable columns share a fixed header over virtualized rows; selecting an entry invokes the existing open-and-analyze command using its game identity after sorting/filtering. Sync settings in that window group the accounts, history limits, and manual sync actions for each server. Synthetic HTTP fixtures, temporary SQLite databases, an injected clock, and actual egui input validate these behaviors without requiring a personal login. Optional Keychain and authenticated tests supplement the fixtures.

The Games home chart draws one history per server from the rank attached to the synced player in each local game. An archive worker rebuilds that series when it loads the account’s indexed games and shares it with the desktop in its snapshot. A paused archive can therefore display its history immediately after reopening. The worker reads Pandanet timestamps in Japan Standard Time, Fox timestamps in China Standard Time, and indexed OGS timestamps in UTC. It projects each instant into the Mac’s time zone at the time of play for the table, date filters, and chart labels. The chart and date sort use Unix timestamps so observations stay in order when local clocks turn back. Date-only records keep their recorded calendar day. The common vertical scale compares rank labels across servers, with a half step for a Pandanet plus rank. [Pandanet’s ranking guide](https://pandanet-igs.com/communities/pandanet/60)

## Training

The framework-independent `training::Trainer` advances blind attempts through explicit engine requests and correlated responses. Its catalog module discovers and stores candidates in the evictable analysis database; attempt history remains in the review database. Candidate identity includes the original game, player/color, engine profile and discovery semantics. Positive and negative results survive restart. Foreground selection shuffles games, while ready candidates retain priority over games needing discovery. Candidates carry a persisted opportunity group keyed by the top searched move and its last occurrence in the original game, scoped to player/profile/game. Session exclusions and durable completions use the group; per-position attempt and review identities remain unchanged. The index retains occurrences at different move numbers so selection can respect the requested continuation length.

`worker::discovery` prepares each synced server/account library sequentially on the existing normal-model process while no review is open. Training setup chooses a server and its player name; completed review indexing finds the corresponding account. It yields on pause, game opening or training entry. Complete durable review passes also refresh the catalog from cached values without issuing new engine work; transient estimates do not count. Each trainer instance has a unique request namespace so late canceled responses cannot enter a later preparation session.

`training::client` owns opponent-model installation, transport and cancellation for active attempts. `training::view` renders blind play and completed reports, with player-perspective score overlays in a separate chart module. Training selection, grading, and suggested-line filtering use points only; ordinary review retains both score and winrate. The full comparison includes both players' moves while grading counts only negative changes caused by the player. Next-problem navigation keeps a session-local exclusion set without marking skipped failures complete. Revealed lines return to the existing review worker and its persistent game tree. See [training policy](training.md) for screening, equal-budget grading, rank calibration, storage, and limitations.
