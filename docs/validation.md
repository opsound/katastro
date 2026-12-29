# MVP validation

Validated on 2026-09-30 with Rust 1.98.1, an Apple M4 Max, and macOS 26.6.2. Sources in `~/KataGo` and `~/katrain` were read-only references. Original SGFs and model weights remain outside Git.

## Behavioral test evidence

The initial implementation of each slice was a minimal interface that allowed its integration tests to run and fail on missing behavior before production implementation. The original MVP and file-dialog repair established 24 integration tests. The subsequent review improvements bring the routine suite to 38 tests; their evidence appears below:

| Slice | Observed red failure | Passing behavior |
| --- | --- | --- |
| SGF review and persistence | Import/play interfaces returned missing-behavior errors | Real parsing, legal captures/ko/pass, atomic illegal-move rejection, persistent nested branches, mainline layout, original preservation, and export/reimport |
| Analysis cache | Cache identity/storage interfaces returned missing-behavior errors | Reopen and rename reuse, partial coverage, valid zeros, profile/history separation, deeper results retained, cache eviction preserves reviews |
| Scheduler | Missing positions produced no request | Full shallow coverage before refinement, out-of-order replies, interactive priority/cancellation, stale replies ignored, noResults handled |
| Engine transport | Engine profile/spawn unavailable | Real subprocess pipes, partial/final results, held responses, termination acknowledgments, and EOF |
| Worker | Open command returned an empty document | Automatic analysis, stored settings, offline cache recovery, and autosaved variations through worker commands |
| UI | Board/navigation controls absent; keyboard input did nothing | Actual board/tree clicks and keyboard/pass input change and persist the selected position; original chart retains gaps and zeros |
| Desktop shell | Initial SGF never reached the desktop through the worker | Startup import and analysis, then actual UI clicks create a variation through worker/SQLite |
| Handicap identity | Reopening setup SGFs produced different semantic identities | Sorted setup properties stabilize identity across repeated parses and compressed setup coordinates |
| Variation after completed analysis | New branch never received refinement, causing a timeout | New variations are evaluated and refined even after the original game has finished |
| Tree visibility | First variation's hit rectangle overlapped the status area | Tree scroll area retains its allocated height; first branch is fully visible |
| Invalid evaluation | Worker remained running after receiving zero visits | Analysis stops with an error while review input remains usable |
| Midgame setup | Partial chart claimed every position had 64 visits | Setup edits remain on the board and final status reports incomplete coverage |
| App packaging | Stub script produced no bundle metadata | Real Mach-O executable, valid launch metadata, executable permissions, and verified local code signature |

Targeted counterfactual checks were restored after the expected failures:

- Removing variation autosave initially survived an insufficient test because a later selection saved the document. The test was strengthened to construct a new review immediately after each played variation. The same mutation then failed on a missing persisted node.
- Removing the SQL visit-count guard failed the cache test: one visit replaced a stored 64-visit result.
- Removing the scheduler's outstanding-coverage gate failed the scheduling test: another request appeared before missing coverage completed.
- Removing board-click dispatch failed the real-input UI test: the expected White stone remained absent.
- The tree visibility, invalid evaluation, incomplete-analysis status, handicap identity, and post-completion variation regressions were reproduced against the preceding implementation before their fixes.

Routine tests use response channels, explicit held-engine replies, and UI stepping; they do not assert GPU speed or sleep for guessed completion times. Graphics previews complement behavioral assertions and are not used as feature proof.

## Real engine and corpus

The explicit real-engine test passed against `/opt/homebrew/bin/katago`, version 1.18.2, with `b10c384h6nbttflrs.bin.gz`. It submits an actual multi-turn analysis request and verifies turn numbers, visit counts, finite score, and bounded winrate. The earlier engine probe also verified streaming and final completion after cancellation.

The release corpus check imported and replayed all **56 SGFs**, covering **10,797 played positions**, in **1.895 seconds** with no failures. This is import/replay time, not neural-network analysis time. No private game contents were copied into fixtures or documentation.

The native desktop binary and the packaged `.app`, launched through macOS Launch Services with `open`, both reported `Katastro renderer: Metal · Apple M4 Max`. The bundled smoke run loaded a private game staged under the ignored `local/` directory and populated all 231 chart positions in the normal application cache. A separate GPU render of the real desktop interaction test was visually inspected. macOS display capture was unavailable to this tool environment, so that preview is a rendered test frame rather than an OS screenshot.

## Application latency

The original `tests/performance.rs` measurements below used the previous policy that cached one-visit results. They are historical evidence, not measurements of the new deepest-only cache policy. The test now finishes a selected deep run before reopening and verifies the persisted subset, rather than expecting all cheap chart points on disk.

The benchmark measures the release worker through real import, scheduling, engine I/O, cache writes, and snapshot delivery. Each trial creates fresh databases and a new engine, evaluates a 25-move game, then a 210-move game on the same warm process. Refinement is paused after chart coverage. Reopening uses the read-only Open command to measure persisted-cache restoration independently of a new search.

| Trial | Engine state | Played positions including root | First estimate | Complete chart | Cached reopen |
| --- | --- | --- | --- | --- | --- |
| 1 | Cold | 26 | 4.394 s | 9.451 s | 1 ms |
| 1 | Warm | 211 | 170 ms | 2.310 s | 40 ms |
| 2 | Cold | 26 | 1.430 s | 2.531 s | 1 ms |
| 2 | Warm | 211 | 176 ms | 696 ms | 42 ms |
| 3 | Cold | 26 | 1.386 s | 3.475 s | 1 ms |
| 3 | Warm | 211 | 172 ms | 1.710 s | 50 ms |

These are local observations, not latency guarantees. The first process includes model/Metal initialization; GPU compilation caches and shared machine activity affect later trials. The engine-only baseline in `engine-probe.json` measured roughly 32.7 seconds for 64-visit analysis of a 220-move game. It used different games and cache controls, so it does not establish a precise application speedup. The application measurements demonstrate the useful outcome: full provisional coverage arrives before deeper work, and reopening restores cached coverage without waiting for KataGo.

## Reproduce

The project requires integration tests before application behavior changes; see [AGENTS.md](../AGENTS.md) for the full workflow. Standard checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Real-engine, corpus, and performance checks require a local KataGo executable, a compatible model, and SGFs for the corpus and performance runs. Set these paths for your machine:

```sh
export KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago
export KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz"
export KATASTRO_SGF_DIR="$HOME/Downloads"
cargo test --release --test engine -- --ignored --nocapture
cargo test --release --test corpus -- --ignored --nocapture
cargo test --release --test performance -- --ignored --nocapture
```

To generate an optional local desktop preview, use a graphical macOS session with a working Metal adapter:

```sh
mkdir -p local
KATASTRO_UI_PREVIEW="$PWD/local/ui-preview.png" cargo test --test desktop
```

The test fixtures contain synthetic game data. Package validation runs automatically on macOS with desktop features enabled. The three real-engine/corpus/performance tests are ignored by default because their local asset prerequisites are explicit.

## Native file-dialog crash regression

The original desktop tests imported their SGF through the startup argument; they did not invoke the operating-system picker. They therefore missed a crash in `rfd::FileDialog::pick_file`: its AppKit `runModal` reentered winit during an active render callback, which aborted with `tried to handle event while another event is currently being handled`.

All four file-picking paths now use `rfd::AsyncFileDialog` with the application's native window as parent. The UI retains a pending future and polls it without blocking. Its waker requests a repaint when selection or cancellation completes. Only one sheet can be outstanding. Open/Export selections become worker commands; engine/model selections become editable settings. Canceling leaves the current review intact.

Three integration tests use actual toolbar/settings clicks and controlled delayed dialog completions to verify SGF import, cancellation, continued worker/UI progress, duplicate-sheet prevention, variation export without changing the original, and persisted engine settings. The initial deferred Open test failed because its completion was discarded; retaining and polling the future made it pass.

An additional explicit native test runs a real eframe/AppKit window in a subprocess, opens and cancels Open twice and Export once, then reopens the saved review to verify preservation. It operates only on its own AppKit windows and needs no system accessibility permission. File-selection delivery is tested through controlled dialog results; the native test verifies real sheet presentation/cancellation and process survival. Restoring the synchronous native picker makes the test fail: the render callback blocks in the modal panel and the process cannot complete its sheet/cancellation sequence. The test terminates that subprocess on timeout. The user's original crash log independently records the winit reentrancy panic. The async implementation was restored and the native check rerun before delivery.

Run `cargo test --test native_dialogs -- --ignored --nocapture` in a graphical macOS session. This fourth prerequisite-dependent test stays explicit so routine test runs do not display operating-system dialogs.

## Navigation, board guidance, and continuous refinement

The integration tests reproduced missing behavior before the fixes: a selected move 80 columns along a long SGF disappeared from the timeline; Down left selection unchanged; pending analysis moved the score heading upward by 28 pixels; refinement stopped at 64 visits; one-visit estimates and unfinished streamed runs were cached; and candidate, next-move, and player-color markers were absent. A rendering check also found that the new candidate list cut off the winrate chart at the default window height, and a test reproduced that before moving the list below both charts. The emblem and navigation arrows now use painted geometry, avoiding missing font glyphs.

The current checks exercise real review commands and temporary SQLite stores, actual UI clicks/keys and rendered shapes, and a controlled engine subprocess:

- Left/Right keeps the full selected highlight inside the timeline viewport; tree-button focus does not disable navigation. Up/Down selects the nearest variation at the same column, skips empty lanes, respects boundaries, and persists selection.
- Pending, provisional, and deeper selected evaluations keep chart bounds fixed, including when candidate results arrive. Both charts fit at the default 1200×860 window size. Scrollbar space and detail slots are reserved.
- Original-game and variation positions continue through 256, 1024, and 4096-visit targets in the scheduler test. The worker remains running and reports its current target; Pause retains that target for display. A held subprocess stream proves that unfinished deep estimates remain visible while being absent from the cache.
- Completed results below 64 visits are transient. Deeper eligible results replace shallower rows; late shallower results do not downgrade them. Startup removes obsolete cheap rows, preserves deep legacy JSON without candidate fields, and restores saved user variations. Pausing/resuming an open review preserves its in-memory estimates.
- Engine candidates follow KataGo's `order`, including skipped-I GTP coordinates, board corners, and passing. The top five survive a deep cache round trip. One-visit requests include policy, and legal policy previews contain no invented per-move score or winrate.
- The best suggestion is visibly blue; board and suggestion-button clicks create/select the expected persistent variation, and parent suggestions disappear on a child with no analysis. Next-move preview consists of separate unfilled arcs in Black/White, follows the original first continuation even after adding a branch, and disappears at a leaf.
- Colored stones beside named players, the right-column depth label, the painted emblem, and visible painted navigation arrows are asserted from actual UI geometry and state changes.

Sixteen targeted mutations each produced a behavioral test failure before restoration: disabling timeline follow, collapsing the pending detail slot, suppressing vertical navigation, capping budgets at 64, allowing cheap caching, removing the deepest-result SQL guard, caching partial replies, reversing candidate order, disabling policy output, changing blue to orange, removing the dotted ring, making legend arrows invisible, giving Black a White stone, clearing the worker target, placing candidates above charts, and discarding transient values on resume. The player-color mutation initially survived because a transparent circle outline satisfied the Black-fill assertion; requiring an opaque fill made that same mutation fail. Mutation output is kept in ignored local logs; every implementation was restored before final checks.

The real-engine test uses a synthetic 9×9 game and the local Metal KataGo/model, runs all three positions through 1, 8, 64, and 256 visits, verifies early policy suggestions, confirms five searched candidates at 256 visits, and reopens SQLite to compare the complete cached evaluations and candidate lists. It complements the subprocess fixture with actual protocol compatibility. Rendered board guidance was also inspected using `KATASTRO_BOARD_PREVIEW="$PWD/local/board-markers.png" cargo test --test ui suggestions_are_ranked`.

### Current latency check

The updated release benchmark passed three trials using the same private corpus and local engine/model. Each cache reopen restored exactly the two completed deep positions present in that trial, rather than the full provisional chart. All cached results had at least 64 actual visits.

| Trial | Engine state | Positions | First estimate | Full provisional chart | Deep-cache reopen |
| --- | --- | --- | --- | --- | --- |
| 1 | Cold | 26 | 1.442 s | 2.556 s | 1 ms |
| 1 | Warm | 211 | 1.212 s | 1.809 s | 41 ms |
| 2 | Cold | 26 | 1.424 s | 3.552 s | 1 ms |
| 2 | Warm | 211 | 180 ms | 724 ms | 41 ms |
| 3 | Cold | 26 | 1.473 s | 2.620 s | 1 ms |
| 3 | Warm | 211 | 1.215 s | 3.854 s | 40 ms |

These measurements include the new policy previews and deepest-only cache semantics. They demonstrate early provisional coverage and reuse of completed deep results; they do not establish a speedup over the historical baseline, whose cache policy differed. Final standard formatting, Clippy with warnings denied, and all 38 routine integration tests passed. The explicit real-engine tests passed (including 256-visit refinement and candidate round trips), and the native Open/Export sheet regression passed in 4.40 seconds.

## Comparable point deltas on the board

The user selected signed score change from the current position, from the moving player's perspective. Five additional integration tests bring the routine suite to 43 tests. Their initial failures showed different circle radii, rank numbers instead of point changes, and no label on the recorded move.

AI candidates and the next recorded move now use one radius and shared numeric formatting. A Black move computes `resulting Black score - current Black score`; a White move reverses that sign. Missing estimates show `--`, and rounded zero displays `+0.0`. The best candidate remains blue. When that candidate was also played, the dotted ring identifies it and one label uses the same search estimate, avoiding a contradictory value from an older child search. A played move outside the candidate list uses the child-position evaluation. Labels update as analysis refines and derive from existing cached results when reopening offline.

Tests exercise rendered text and geometry through real SGFs, UI input, and temporary SQLite stores. They cover Black and White signs, gains and losses, equal circle sizes, policy previews without fabricated scores, a played candidate with deliberately conflicting old child analysis, selecting that existing move without duplicate branches, refinement and offline cache restoration, and labels fitting a 19×19 board at the minimum window size. Seven temporary regressions produced behavioral failures: smaller candidate circles, omitting the current-score baseline, reversing White's sign, hiding the recorded label, drawing overlapping duplicate labels, turning missing estimates into zero, and disabling font fitting. Each was restored before final checks.

Formatting, Clippy with warnings denied, and all 43 routine integration tests passed. The native Open/Export sheet check passed in 4.13 seconds. The engine protocol and cache schema did not change for this UI improvement.

## Variation assessments in both charts

Five additional integration tests bring the routine suite to 48 tests. Before implementation, the original curve stayed bright past a fork, no variation assessments were drawn, and clicking a branch assessment selected the original position at that depth. All five tests ran and failed on those observable behaviors before the production change.

The charts now share a fixed Black perspective across the played game and variations. While a branch is selected, the common prefix retains its normal color, the original continuation becomes dim, and a gold curve follows the selected branch through its saved first-child continuation. Nested selection follows that branch's actual ancestors back to the first departure from the original game; it does not mix sibling assessments. The selected marker appears on its own evaluation, including when the position belongs to a variation. Clicking at a depth chooses the nearer of the active and original evaluations, with the active branch preferred for equal or unavailable assessments. Branches longer than the original game remain visible and selectable. Returning to the original game restores its full curve.

Tests use actual imported SGFs, legal variation moves, temporary SQLite reviews, real chart geometry, and pointer/tree input. They verify both points and winrate values, prefix/future styling, saved continuation beyond the selected node, nested and sibling selection, review reopen, disconnected analysis gaps, valid zero results arriving during refinement, the selected marker, and chart navigation including beyond the original game's final move. Eight temporary mutations failed before restoration: removing dimming, truncating saved continuation, dimming from a nested fork instead of the first departure, bridging missing evaluations, dropping zero assessments, restricting the selected marker to the original game, routing every chart click to the original game, and clipping variation data to original length.

The engine protocol, scheduler, and cache schema are unchanged. An optional rendered preview can be generated with `KATASTRO_CHART_PREVIEW="$PWD/local/variation-charts.png" cargo test --test ui variation_charts_dim -- --nocapture`.

Final formatting, Clippy with warnings denied, and all 48 routine integration tests passed. The explicit native Open/Export sheet check passed in 3.78 seconds. The rendered variation-chart preview was generated and visually inspected in addition to the behavioral assertions.

## All candidates with point-loss colors

The user chose every returned engine candidate with strength-based colors. Five new UI integration tests bring the routine suite to 53 tests; two existing scheduler/cache tests were strengthened to require candidates beyond five. Before implementation, those scheduler tests failed on truncated searched and policy lists. The five UI tests failed on missing later board candidates, identical green colors for different losses, unreachable sidebar candidates, and a poor Pass alternative lacking a strength color. Test harness scrolling uses simulated frames until animations settle, without wall-clock sleeps.

The parser now retains the complete ranked `moveInfos` list and all legal policy previews. Both the board and the sidebar use a shared color function: best searched recommendation blue; alternatives green through 0.5 points lost, then continuously interpolated through yellow at 1.5, orange at 3, and red at 6 or more. Loss uses the moving player's perspective and the best recommendation's score, rather than rank or the root score. Unscored moves are neutral gray; the leading policy preview has a blue outline. Alternatives below 25 visits use reduced opacity, with search effort distinguished from a formal confidence measure. Circle labels retain the user's previously chosen point change from the current position, including when that differs from the color metric.

The candidate sidebar virtualizes every row within a reserved height and retains wheel gestures at its boundaries, preventing list scrolling from displacing the charts. Every board candidate remains clickable through the board's normal input, and later sidebar candidates including Pass create/select persistent review nodes. The recorded move shares one label with a matching candidate even beyond rank five. The legend explains the color thresholds and its tooltip describes subdued and unknown evaluations.

Tests cover Black and White, near-best moves, intermediate and severe losses, smooth color changes under small refinements, low visit counts, missing scores becoming evaluated, a 2×2 position with only one empty intersection plus Pass, policy-preview styling, later board/sidebar input, persistence, candidate/recorded overlap beyond five, and stable charts during sidebar scrolling. Fifteen temporary regressions each produced behavioral failures before restoration: searched-parser cap, policy-parser cap, board cap, duplicate recorded labels beyond five, rank-only green colors, the wrong score baseline, reversed White perspective, full-strength low-visit colors, green unknown scores, quantized color steps, a green best recommendation, missing policy outline, sidebar cap, wheel leakage, and suppressed later-row dispatch.

The real Metal KataGo/model check refined three synthetic 9×9 positions through 1, 8, 64, and 256 visits. At each reply it compared the parsed candidate count with the actual engine output. Final searched counts were 25, 12, and 12; reopening SQLite restored the full evaluations and candidate arrays exactly. The cache schema and analysis compatibility profile are unchanged, preserving eligible older deep results; previously truncated candidate lists expand when analysis refines. An optional board preview uses `KATASTRO_CANDIDATE_PREVIEW="$PWD/local/candidate-colors.png" cargo test --test ui all_scored_candidates_are_visible -- --nocapture`.

Final formatting, Clippy with warnings denied, and all 53 routine integration tests passed. Both explicit real-engine tests passed in 6.58 seconds; the native Open/Export sheet regression passed in 3.76 seconds. The candidate-color preview was generated and visually inspected alongside the behavioral assertions.

## No full-board policy flash after playing

Showing every legal policy preview on the board caused a new regression: after a stone was placed, its one-visit evaluation briefly filled the remaining intersections with gray markers. Two additional integration tests bring the routine suite to 55 tests. Before implementation, the first test placed a real board move and accepted a scheduler response containing 361 legal policy previews on a 19×19 board; the first policy frame failed on a filled gray circle at A19. The second test failed because an unscored preview filled the next recorded move's hollow marker.

The board now draws only candidates with a point estimate. All policy data remains in memory and in the scrollable sidebar, including its last Pass entry; early position score/winrate still appear. There is no timer or visit-count threshold delaying searched candidates: a streamed eight-visit result immediately shows all seven scored candidates in the test, including a zero-visit candidate and candidates beyond five. Real board input on a later candidate creates a persistent variation. Current-position selection, rather than a retained parent overlay, determines the board annotations.

The recorded-move label suppresses duplicate text only when a matching candidate is actually drawn. A hidden policy preview therefore leaves the dotted marker unfilled and its child-based point delta visible, for both Black and White. Prior candidate tests now check gray unknown scores in sidebar buttons and equal marker sizes using scored candidates with an unevaluated recorded child.

Seven temporary regressions produced behavioral failures before restoration: drawing policy-only board markers, suppressing the recorded label because of a hidden preview, capping scored board candidates at five, hiding lightly searched candidates, truncating sidebar previews, discarding early position values, and retaining the parent's board suggestions. These tests use actual review/SQLite input, scheduler JSON acceptance, rendered geometry, and simulated UI frames; no wall-clock sleeps or GPU timing assertions are involved. The engine protocol, scheduler, and cache schema are unchanged.

Final formatting, Clippy with warnings denied, and all 55 routine integration tests passed. This repair changes board rendering and duplicate-label detection; the preceding real-engine and native-dialog evidence remains documented above.

## Group strength toggle

Five new behavioral integration tests bring the standard suite to 60. The minimal UI/analysis interface ran before implementation: the actual toggle produced no green tint at B8, missing ownership produced no pending indicator, refinement requests omitted ownership, and malformed arrays were accepted. The worker check also first failed with an engine fixture that omitted the requested ownership payload; that controlled subprocess now returns maps only when requested. These are behavior failures rather than compile failures.

The default-off toggle tints existing stones and outlines strict connected chains. Tests inspect actual painted circles and boundaries for Black and White, live/unsettled/dying readings, diagonal separation, connected-chain averaging, weak broken versus decisive solid outlines, and absence of internal seams. Clicking the toggle restores the normal stones. Board clicks still create autosaved variations, selection retains the toggle, parent ownership disappears on an unanalyzed child, and subsequent child estimates replace it. Legacy cached JSON lacking ownership stays pending instead of painting zero-valued groups; genuine zero ownership is unsettled. A 900×680 UI test verifies exact board bounds while ownership arrives and working Pass input.

Scheduler tests accept real protocol-shaped JSON through position/history mappings, retain ownership alongside score/winrate during 8/64/256 refinement, and reopen actual temporary SQLite stores to compare complete deepest results. An attempted 64-visit replacement cannot downgrade a cached 256-visit map. Reopen continues at 1024 visits without repeating cheap coverage. Wrong array lengths, out-of-range numbers, strings, and null payloads are rejected while a previous usable evaluation remains intact. The worker/subprocess test verifies maps crossing background snapshots and returning from the cache with engine/model paths unavailable.

Fifteen temporary mutations each caused a behavioral test failure and were restored: disabling the overlay, forcing it on, reversing White's perspective, merging diagonal neighbors, removing chain averaging, drawing internal boundaries, making every outline solid, making every outline broken, keeping parent ownership, disabling the request flag, dropping response ownership, omitting ownership from serialization, accepting wrong lengths, accepting out-of-range values, and letting shallow results overwrite deeper maps. Mutation logs remain under ignored `local/`.

The explicit Metal KataGo test refined three synthetic 9×9 positions through 1, 8, 64, and 256 visits. Refinement responses contained 81 bounded ownership entries, exactly matching the parsed arrays; full evaluations and ownership survived the SQLite round trip. The one-visit coverage pass retained its previous request behavior and omitted ownership. Final candidate counts were 25, 10, and 11. This real-engine run took 6.29 seconds after compilation; it is protocol evidence, not an application speedup claim. The GPU-rendered test frame was generated and visually inspected using:

```sh
KATASTRO_GROUP_PREVIEW="$PWD/local/group-strength.png" cargo test --test group_strength toggle_colors_connected
KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz" cargo test --release --test engine live_scheduler_refines -- --ignored --nocapture
```

Formatting, Clippy with warnings denied, and all 60 standard integration tests passed after restoring the mutations. The cache identity and deepest-result policy remain compatible with earlier chart data. Existing maps are reused offline; missing maps arrive on subsequent refinement. The display estimates expected ownership under continued play and does not claim a calibrated survival probability or a life-and-death proof. Native dialog handling is unchanged, so the prior explicit dialog evidence remains above.

## Fast ownership backfill and clearer group markers

The user found ownership slow to appear and orange/red outlines hard to see against the board. Five new routine integration tests bring the suite to 65, with an additional explicit real-engine latency benchmark. Before production changes, tests failed because a missing map requested 65,536 visits instead of a bounded pass, lower-visit ownership was discarded behind deeper chart values, a completed map could not backfill a deep cached chart, no opaque status rings were drawn, and the group legend falsely used the chart's 16,384 visits. An existing selected-variation test was strengthened: reverting interactive one-visit ownership reproduced its missing-payload failure before restoration.

Ownership now has a separate actual-visit count. The selected position receives ownership with an interactive one-visit result, and cached deep charts with missing maps get a prioritized 64-visit request. Streaming maps display independently of chart depth. Points, winrate, and candidates retain their highest chart visits; ownership retains its highest map visits. Persistence merges completed components in an immediate SQLite transaction, rejects sub-64 ownership even when carried with deep chart values, and preserves a prior deep map when later chart replies lack ownership. The scheduler returns original response values for final-result caching rather than merged transient display state. Metadata-free legacy maps infer their original root depth. Group labels show actual map visits and identify sub-64 previews as quick estimates.

The user selected opaque colored rings on stones plus dark halos around chain outlines. UI tests compare actual ring colors and full opacity for Black/White pairs of all three statuses, require matching wider dark strokes beneath red/orange solid and dashed boundaries, exercise legal variation input, and verify unchanged board bounds when a quick-map legend becomes a 64-visit legend. A GPU-rendered preview was inspected using `KATASTRO_GROUP_PREVIEW="$PWD/local/group-rings-and-halos.png" cargo test --test group_strength toggle_colors_connected`.

Fourteen deliberate regressions caused behavioral test failures before restoration: uncapped missing-map requests, omitted interactive one-visit ownership, dropping lower-visit maps, downgrading charts, coupling map depth to chart depth, replacing deep maps with cheaper late maps, passing merged transient state to cache writes, ignoring cache backfill, persisting cheap carried maps, displaying chart depth in the group legend, removing rings, reducing ring opacity, removing solid-outline halos, and removing dashed-outline halos. Logs remain under ignored `local/`.

### Measured latency

The benchmark uses the real background worker, local Metal KataGo 1.18.2, the same b10 model, and two private 19×19 games with 232 and 285 positions. It uses actual legacy cache results at 4,096 visits, rather than inventing chart values. A read-only snapshot of those results was frozen in ignored local storage, so before/after measurements use the same games, selected nodes (116 and 142), profile, and cached depth. Both versions warm the engine before measurement; the clock runs from OpenAndAnalyze to the first ownership-bearing snapshot for the selected position. Three trials per game produced:

| Game positions | Before, three trials | After, three trials |
| --- | --- | --- |
| 232 | 22.557 s, 22.542 s, 29.069 s | 0.394 s, 0.384 s, 0.395 s |
| 285 | 17.374 s, 19.218 s, 23.104 s | 0.375 s, 0.370 s, 0.375 s |

Across all six observations, median readiness fell from 22.550 s to 0.380 s. Earlier maps used roughly 4,100 visits; the fast displayed maps used 35–38 visits and are explicitly provisional. Every measured snapshot retained the original 4,096-visit chart or a deeper result. These are warm local worker measurements, not an accuracy equivalence claim or a guarantee including cold model startup. The original SGFs and production databases were read-only; imports, selections, cache writes, and analysis ran in temporary storage.

The benchmark read the cache format of that time, which later versions replace, so it was removed with it.

Both explicit real-engine tests passed: one-visit requests returned board-sized bounded ownership maps, and three positions refined through 1/8/64/256 visits with exact deepest cache round trips. Final candidate counts were 25, 11, and 18; protocol checks ran in 5.43 seconds after compilation. Native dialog handling is unchanged; prior dialog evidence remains documented above.

Final formatting, Clippy with warnings denied, and all 65 standard integration tests passed after restoring the counterfactual changes. The packaged app is rebuilt from the verified implementation.


## Untinted stones and thinner group boundaries

The user found that alive groups were visually too similar when stone fills were tinted and requested thinner group borders. Two new integration tests were written before the drawing changes. The first compared actual stone fills with Group strength off and on, and failed on an extra translucent green fill at B8. The second failed on the oversized colored boundary. The tests use real SGF parsing, actual toggle and board clicks, and temporary review databases; they cover both stone colors across live/unsettled/dying readings, preservation of strength outlines, and reopening an autosaved variation.

The overlay now leaves stone fills unchanged. Opaque inscribed status rings and exposed chain boundaries carry strength colors. Colored chain boundaries shrink from 2.5 to 1.5 points, and their dark contrast halos from 5.5 to 3.2 points. Existing overlay tests now detect colored rings rather than depending on the removed tint, preserving their chain-averaging, perspective, navigation, pending-map, and board-input assertions. The tooltip and current product documentation describe the new treatment.

Four temporary regressions were detected and restored: reintroducing all stone tints, tinting only White stones, restoring the thick colored border, and restoring the thick halo. Red/green and mutation logs are in ignored local storage. The routine suite now contains 67 tests. The previous real-engine and latency evidence remains applicable because this follow-up changes only rendering and its tests.


Formatting, Clippy with warnings denied, and all 67 standard integration tests passed after restoring the rendering mutations. An explicit preview attempt (`KATASTRO_GROUP_PREVIEW="$PWD/local/group-no-tint-thin.png" cargo test --test group_strength toggle_colors_connected`) could not create a GPU render state in the current restricted session: `No adapter found`. The ordinary headless rendering/input tests passed; the newest appearance has no GPU screenshot evidence from this session.


## Visual-only AI hints and slimmer inscribed rings

The user requested a default-on AI suggestion toggle beside Group strength, keeping ongoing background analysis active, and asked to halve the inscribed strength rings. Three new UI integration tests and a strengthened ring assertion were written before production behavior. After adding only the checkbox interface, the tests failed on candidates still being painted, a played marker still filled by an overlapping candidate, and board hints remaining visible during a controlled engine run. The ring test failed because its old maximum width was four points. These red runs were behavioral failures. The sidebar input fixture uses a tall window to ensure the clicked row is visible, and empty-intersection checks exclude the board's small star points.

AI moves starts enabled and changes only board drawing. Tests check actual filled circles and delta text, adjacent toggle placement, stable board bounds when switching, continued group markers, navigation and fresh-analysis updates retaining the off setting, clickable sidebar moves, and reopening the resulting saved variation with its original main line intact. Both Black and White played-move markers retain their hollow outlines and exactly one signed point delta when a matching AI suggestion is hidden, and regain their blue candidate fill when restored.

The background test uses the real worker and a controlled fake engine subprocess. A named-pipe barrier holds the first 256-visit request after complete 64-visit coverage. The actual UI click emits no review or engine commands; releasing the barrier produces completed deeper results and full coverage while the application remains running and board hints remain hidden. Synchronization uses channels and bounded deadlines, with no arbitrary sleeps. Sidebar suggestions still render after the update.

Inscribed rings shrink from 2–4 to 1–2 logical points, exactly half their prior width. They retain opaque, identical status colors across Black and White stones. The untinted stone fills and the thinner external group boundaries remain covered by the preceding tests.

Nine temporary regressions were detected and restored: defaulting hints off, ignoring the drawing toggle, resetting it every frame, suppressing the played-move score, pausing analysis, restarting analysis, letting Group strength re-enable hints, hiding the recorded-move ring, and restoring thick inscribed rings. Logs remain under ignored local storage. The standard suite now contains 70 integration tests. The previous real-engine protocol and latency results still apply; this follow-up changes GUI rendering and the controlled test fixture. The current session still exposes no GPU adapter for an explicit screenshot preview.


After restoring all nine mutations, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` passed; the latter ran all 70 routine integration tests with zero failures. Final logs are in ignored `local/board-ai-toggle-half-ring-final.log`.


The release bundle was rebuilt with `bash scripts/package-macos.sh "$PWD/local/Katastro-next.app"`. The installed `local/Katastro.app` passed `codesign --verify --deep --strict --verbose=2`; its binary contains the new AI moves control. The previous app was retained as ignored `local/Katastro-23637d8.app`. The running application was not terminated or relaunched.

## Suggestions after successive variation moves

The user reported missing variation hints, then found them working in another game. Investigation reproduced a specific queueing case rather than establishing that every variation was affected: the original-game one-visit coverage request and a previous interactive one-visit request could fill both slots. Moving again retained both, leaving the newest variation without analysis until older work finished.

Two integration tests were written before changing production behavior. The application/scheduler test failed because no request could be issued for the newest branch. The UI/worker test held those two older requests in a controllable fake subprocess, clicked D6 and E5 on the actual board, and timed out with selection 3, no evaluation, and original coverage 0/2. Both failures reached the intended missing behavior with working SGF, SQLite, UI, and engine fixtures.

Selection now cancels superseded interactive work even at one visit, preserving the original-game quick coverage request. The tests obtain scored 64-visit suggestions before original coverage finishes, verify a blue F5 marker with a +1.5 point delta, play it through the sidebar, and reopen the persistent branch and cached suggestion with the imported main line intact. The core test then completes the original chart using its original request. Late `noResults` for the canceled branch cannot prevent the new hints. Synchronization uses explicit diagnostic barriers and bounded channel deadlines, with no arbitrary sleeps or GPU timing assertions. One-visit policy previews still stay off the board until point estimates arrive.

Three deliberate regressions were detected and restored: retaining the obsolete one-visit interactive request (also detected through UI/worker input), canceling original coverage, and omitting the selected position's scored follow-up. The over-cancellation mutant initially survived; the test was strengthened to require completion of the chart from its original request, and that mutant then failed. These checks establish outcomes beyond request counts. Logs are in ignored `local/variation-hints-*.log`.

After restoring those mutations, formatting, Clippy with warnings denied, and all 72 routine integration tests passed. Both explicit real-engine tests were attempted again with the documented executable/model and exited before returning any analysis. A direct run with the application's identical config confirmed `Metal backend: Failed to create Metal device` and failure to create the MPSGraph handle in the current restricted session. The prior live-engine successes above remain historical evidence; this repair has controlled-subprocess and headless UI evidence, without a new live-engine pass. Logs are in ignored `local/variation-hints-final.log`, `local/variation-hints-real-engine.log`, and `local/variation-hints-engine-diagnostic.log`.

The release app was rebuilt, verified with `codesign --verify --deep --strict --verbose=2`, and installed as ignored `local/Katastro.app`. Its previous bundle is retained as `local/Katastro-before-variation-hints.app`. No running app was terminated or relaunched.

### Verification after lifting session restrictions

Before publishing, the session gained unrestricted filesystem and network access. Both explicit real KataGo tests then passed with the documented engine and model: three positions refined through 1/8/64/256 visits, final candidate counts were 29/10/13, and deepest completed results round-tripped exactly through SQLite. The run took 6.67 seconds after compilation. This resolves the earlier Metal initialization limitation for the final implementation; the failed restricted attempts remain recorded above.

The latest untinted stones, thin chain boundaries, and halved inscribed rings also rendered successfully on the GPU. The preview was inspected after `KATASTRO_GROUP_PREVIEW="$PWD/local/group-final-no-tint-thin.png" cargo test --test group_strength toggle_colors_connected -- --nocapture` passed. The image and logs remain in ignored local storage; the figure uses a synthetic SGF. No app implementation changed during these final checks.

## Simplification and correctness pass

The pass reviewed the SGF/rules/tree, cache, scheduler, engine transport, worker, desktop/dialog integration, and board/chart rendering. Four new integration tests reached behavioral failures before their fixes:

| User benefit | Observed failure | Passing outcome |
| --- | --- | --- |
| Export leaves the source SGF intact | Export to a hard-link alias replaced the original bytes | Original, symbolic-link, and hard-link targets are rejected; a separate export retains the variation |
| New Zealand games follow the engine's rules | A legal two-stone suicide was rejected by positional superko | Different next-player states remain legal, identical situations are rejected atomically, and the branch reopens correctly |
| The played line survives child reordering | Actual UI preview followed the variation; a later export assertion exposed a changed primary game | Real UI navigation, preview, top-row layout, persistence, and exported final board follow the frozen line; variation continuation still works |
| Storage errors appear without extra user input | The worker published an error but sent no UI wake notification | Startup failure supplies both the error snapshot and an explicit wake event |

The reordered-tree fixture creates its branches through Review commands, then reorders only the persisted child list while retaining frozen main-line IDs. The UI test opens that real SQLite document through the worker, clicks Next and tree nodes, and reopens/exports it. The New Zealand check matches `~/KataGo/cpp/game/rules.cpp`'s situational ko and multi-stone suicide settings. All fixtures are synthetic; synchronization uses channels and bounded deadlines without arbitrary sleeps.

Continuation ordering, cache-key hashing, and snapshot notification now have shared implementations. The unused recursive OpenAndAnalyze handling was folded into the normal open path; cached snapshots still publish before engine startup. The cache-key serialization/version is unchanged. The README shrank from 1,139 to 183 words, with detailed test invocations moved into this document.

Ten temporary regressions failed their integration checks before restoration: checking source aliases by pathname, using positional NZ ko, ignoring NZ superko, selecting continuation by child order, laying out by child order, exporting by child order, navigating by child order, previewing by child order, desynchronizing scheduler/persistence cache keys, and omitting startup-error wakes. Logs are in ignored `local/code-pass-*.log`.

Final formatting, Clippy with warnings denied, and all 76 routine integration tests passed. Both explicit real Metal KataGo tests passed: three positions reached 256 visits with final candidate counts 25/7/14 and exact deepest cache round trips. The read-only corpus check replayed 65 SGFs and 12,334 positions with no failures (2.034 seconds); this is an import/replay measurement, not an analysis speedup. Original game files, engine sources, and production databases were unchanged.

The release bundle was rebuilt and passed strict/deep code-signature verification before replacing ignored `local/Katastro.app`. The previous bundle remains at `local/Katastro-before-code-pass.app`; running applications were not terminated or relaunched.

## Full-height board and review sidebar

The user's OGS screenshots guided the board-first layout. The application header and full-width footer are removed. Players, file actions, board toggles, charts, move buttons, keyboard shortcuts, status, and the variation tree now occupy the right column. Its tree and navigation remain visible while analysis details scroll. The board uses the largest square that fits the remaining full-height area, with narrow margins; neither status changes nor arriving group estimates shrink it.

Two new integration tests exercise real SGFs, temporary SQLite review stores, and actual pointer/keyboard input at 1600×900, 1200×860, and 900×680. Before implementation, the layout test failed because player controls occupied the board area. The long-name test then failed because a player label spilled out of the sidebar. Subsequent assertions exposed a 20-point shift when ownership arrived and a painted error clipped by the status panel. Fixed legend space and truncated labels with full-text hover help resolved those failures.

The tests place and select persistent branches from the relocated buttons/tree, play a candidate after scrolling the narrow analysis column, resize the window, verify retained toggle state, and reopen the review with its original main line intact. The UI adapter now carries the actual source path. That exposed winrate clipping at the default size; the strengthened chart check compares against the fixed navigation buttons, and more compact charts made it pass. Existing navigation, candidate, chart, group, controlled-worker, and dialog checks remain in the regression suite.

Ten temporary mutations produced behavioral failures and were restored: adding a global header, reserving old move-bar space on the board, moving the sidebar below the board, suppressing move-button commands, suppressing tree selection, resetting the AI toggle, removing player truncation, dropping the fixed group-legend height, clipping long status text, and enlarging charts beneath the fixed controls. Logs remain in ignored `local/layout-*.log`.

GPU-rendered wide-layout and actual desktop/worker previews were generated and visually inspected. They use synthetic games and supplement the input/persistence assertions. Reproduce them in a graphical macOS session with a Metal adapter:

```sh
KATASTRO_LAYOUT_PREVIEW="$PWD/local/layout-wide.png" cargo test --test ui height_filling_board -- --nocapture
KATASTRO_UI_PREVIEW="$PWD/local/layout-desktop.png" cargo test --test desktop -- --nocapture
```

Final formatting, Clippy with warnings denied, and all 78 routine integration tests passed after restoration. The explicit native Open/Export sheet regression also passed. Engine, scheduler, and cache behavior are unchanged; this layout pass does not claim new engine performance measurements.

The release bundle was rebuilt and passed strict/deep code-signature verification before replacing ignored `local/Katastro.app`. The previous bundle remains at `local/Katastro-before-sidebar.app`; no running app was terminated or relaunched.

## Import and analysis preparation audit (November 2026)

The audit covered SGF decoding and rules replay, review persistence, cache identity, request scheduling, engine transport, worker snapshots, and desktop rendering. Two repeated-work costs were addressed:

- Import previously reconstructed the board from the root for every node. It now validates each tree edge once, copying board and ko history only at forks. Setup application and move application are shared with selected-board replay. All sibling variations are still validated before the imported review replaces the current document.
- Preparing each analysis position previously cloned the complete document to clear the root move. It now constructs the initial board directly from handicap, setup stones, and explicit player properties, keeping any root move in the move history. Position serialization, cache keys, source identity, and saved-review formats are unchanged.

Full-document snapshot copies and repeated model/executable hashing on Analyze remain potential follow-ups. This pass did not change them: they need separate worker/UI allocation measurements and careful invalidation behavior. No inference or UI frame-time speedup is claimed here.

### Evidence and measurements

Before implementation, an explicit release benchmark recorded a baseline and a second unchanged run failed the required 25% reduction. It uses the same 413 private local SGFs (80,043 positions), verifies their aggregate content fingerprint, and reports the median of three passes. Inputs are already in memory: the timed import phase includes parsing and legal-tree validation; the second phase constructs every analysis position. Real SQLite imports, final-board selection, and replay are also exercised outside the timed sections. Original SGFs are read-only and neither names nor game content are committed.

| Metric, whole corpus | Baseline | After |
| --- | ---: | ---: |
| Parse and validate | 13.169 s | 0.201 s |
| Prepare all analysis positions | 3.158 s | 0.681 s |

Measured on Apple M3, macOS 26.6.2, Rust 1.101.0-nightly, release profile. These are local CPU measurements, approximately 65.6× and 4.6× respectively; they do not include file dialogs, database lookup latency, model startup, or KataGo search. Timing assertions run only in the explicitly invoked benchmark, never in routine tests.

Two new characterization integration tests passed before the refactor and stayed green afterward. They cover sibling ko isolation, rejection of an illegal non-main-line branch without replacing the current review, setup-history reset, persistent variation selection, root setup plus a root move, explicit White-to-play, identical equivalent engine histories, and per-position cache round trips. Temporary mutations that skipped sibling validation, retained pre-setup history, or treated the root move as setup each produced behavioral failures before restoration. Restoring repeated import-prefix replay raised import time to 12.864 s and failed the import benchmark; restoring whole-document cloning raised position preparation to 3.042 s and failed its separate metric. Both optimizations were restored afterward. Raw logs and timings remain under ignored `local/`.

Reproduce the baseline on the old implementation, then compare on the new implementation (same compiler/profile and unchanged corpus):

```sh
mkdir -p local
KATASTRO_SGF_DIR="$HOME/Downloads" KATASTRO_PERF_RECORD=local/import-baseline.json cargo test --release --test import_performance -- --ignored --nocapture
KATASTRO_SGF_DIR="$HOME/Downloads" KATASTRO_PERF_BASELINE=local/import-baseline.json cargo test --release --test import_performance -- --ignored --nocapture
```

### Fox investigation

The supplied Fox SGF imported and all 213 positions returned real KataGo analysis through `Client::OpenAndAnalyze` **before any production change**. The full private corpus also imported and replayed successfully before the refactor. Its duplicate `AP` properties, versionless `AP[foxwq]`, UTF-8 names without `CA`, `KM[0]`, and `HA[1]` are already accepted. The explicit zero komi and Black-to-play are retained. No speculative Fox rules/komi correction was made, and no Fox-specific parser failure was reproduced; the user's app symptom/error is still needed to identify that reported problem.

A small synthetic Fox fixture now covers the public Review API, temporary SQLite databases, and a controlled fake subprocess through 1/8/64-visit coverage and refinement. It checks player text, final board, unchanged original game, saved variation, SGF export, exact cache restoration, and omission of the cheap pass after reopening. The same fixture has an explicit real-engine test. A separate opt-in test reads the user's supplied path and checks full chart coverage through the background worker with real KataGo, without embedding the private file or its moves.

```sh
KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz" cargo test --test fox live_fox_analysis_and_cache -- --ignored --nocapture
# Set KATASTRO_TEST_SGF to the private Fox SGF's full path.
KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz" cargo test --test fox live_local_fox_worker_import_and_analysis -- --ignored --nocapture
```

Both explicit tests require a working local KataGo executable and model, with Metal access for this installed binary. They do not use production review/cache databases. The local `~/KataGo` reference checkout was absent during this pass; the installed engine and `~/katrain` reference remained read-only.

Final verification: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` passed (81 routine tests; nine opt-in tests excluded by default). Both existing real KataGo tests and both new live Fox tests passed on the restored implementation. The scheduler reached 256 visits with exact cache restoration; the private Fox file again reached 213/213 analyzed positions. The final repeated performance check passed at 0.199 s for import and 0.708 s for position preparation. The release app was rebuilt at ignored `local/Katastro.app` and passed `codesign --verify --deep --strict`. Live AppKit sheet and optional GPU screenshot checks were not rerun for these core-only changes; their existing invocations and prerequisites above remain applicable.

## Fox opening point balance correction (2026-11-09)

The newly supplied even-game SGF exposed a different Fox import bug: its `KM[375]` was sent literally to KataGo, producing **−203.397 points at one visit** on the empty board. This is the [reported Fox komi encoding issue](https://github.com/SabakiHQ/sgf/issues/11); the previous zero-komi fixture could not expose it. Import now recognizes root Fox application metadata, including duplicate AP properties in either order, and converts the known Chinese `375`/`325` and Japanese `650` encodings to point komi. Already normalized values, explicit zero/handicap komi, unrelated applications, and unrecognized values remain unchanged. The source SGF remains byte-for-byte unchanged; exports contain standard komi.

The observable benefit is a meaningful opening chart and reusable analysis for Fox games. A regression that passes the encoded value through would restore the extreme score. A separate persistence risk is losing saved variations when corrected komi changes the document identity, or displaying old analysis if the saved document retains 375-point komi. Import recovers the legacy review when no corrected review exists, retains its variations, selection, and frozen main line, and saves under the corrected identity. Old analysis stays under its incompatible komi key; it is never copied into the corrected cache.

### Test evidence

Three new integration tests in `tests/fox.rs` failed behaviorally before production changes: the scheduled request contained 375 instead of 7.5, the legacy −200-point cache populated the chart, and the encoded-komi compatibility cases failed. They now pass through real SGF parsing, temporary SQLite databases, application commands, and the controlled fake engine. They cover 1/8/64-visit coverage/refinement, cache restoration without a repeated cheap pass, persisted multi-move variations and selection, legacy review recovery, rejection of an incompatible 16,384-visit cached score, standard SGF export, idempotent reimport, and unchanged source bytes. The metadata matrix also checks duplicate/versioned AP, ordinary non-Fox komi, comment text resembling AP, and zero/handicap values.

Four temporary mutations each caused a behavioral test failure: passing through 375, disabling the legacy review lookup, restoring the encoded komi on the saved document, and exporting the encoded value. All mutations were restored, and the focused suite passed afterward. Logs are under ignored `local/fox-komi-*.log`.

The explicit local-file test also failed against real KataGo before the fix with −203.397 points. Afterward, the same file reached **150/150 analyzed positions** and its opening evaluated to **−0.796 points at 64 visits**, with komi 7.5. These are observed search estimates, not fixed expected scores or a performance claim. The live synthetic Fox test now covers both zero komi and encoded 7.5 komi, including persisted analysis on reopen.

Final checks passed: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (84 passed; nine opt-in tests excluded by default). Both live Fox tests, both existing live engine tests, and the private local SGF corpus import/replay check passed explicitly. The release bundle at `local/Katastro.app` was rebuilt and passed `codesign --verify --deep --strict`. Live AppKit/GPU checks were not rerun for this import/persistence change; their prerequisites and invocations remain documented above. No private game files, databases, or engine assets are included in Git.

Reproduce with a working local KataGo executable/model and Metal access for this installed engine. The private local test requires an empty-board opening; it uses temporary review/cache databases and never modifies the input SGF.

```sh
cargo test --test fox
KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz" cargo test --test fox live_fox_analysis_and_cache -- --ignored --nocapture
# Set KATASTRO_TEST_SGF to the affected private SGF's full path.
KATASTRO_TEST_ENGINE=/opt/homebrew/bin/katago KATASTRO_TEST_MODEL="$HOME/katrain/katrain/models/b10c384h6nbttflrs.bin.gz" cargo test --test fox live_local_fox_worker_import_and_analysis -- --ignored --nocapture
```


## Pandanet sync and game library (2026-11-12)

The user can connect Pandanet once, remember the login in macOS Keychain, and browse synced games directly from **Games**. Automatic checks run on startup and every 15 minutes while the app is open. The recent-history cap defaults to 200; increasing it backfills, and lowering it preserves older downloads. Two downloads can overlap. A malformed individual response is recorded for retry while other games continue. Originals and saved review variations remain separate.

Regressions would include fetching only the first archive page, re-downloading on each login, suppressing failed older records behind a known page, silently losing cancellation progress, blocking review input during a request, or requiring a file picker to open an already synced game. Tests exercise the public sync service with real temporary SQLite databases and SGF parsing, the threaded client with an injected clock, and actual egui input through DesktopApp. Synthetic local HTTP fixtures supply archive pages, authentication failures, redirects, malformed SGFs, and transient failures. Gates/channels control concurrent requests and startup shutdown; routine tests do not assert network speed or use arbitrary sleeps.

### Red, green, and mutation evidence

The initial service interfaces compiled before the behavioral implementation: pagination/persistence, scheduling, cancellation/retry, authentication errors, session-only login/forgetting, and redirects failed through missing downloads or accepted invalid responses. The initial background worker did not publish a completed sync, the desktop had no Pandanet action, and the Keychain stub returned no saved password. Each test passed after its production behavior was implemented.

Follow-up failures established the requested changes: the history-cap test downloaded three games instead of two; gated downloads admitted only one request before release; an HTML response prevented the other valid game from being saved; and the library test could not find Games. Additional red tests exposed automatic-sync preference loss after interruption, failed manual-login recovery, an older failed record hidden by a known page (three games instead of four), and a fresh request starting after the app closed during worker startup. Those cases are now green. A characterization test also confirms that changing the session-bearing links causes zero duplicate transfers and deleting one original causes exactly one replacement transfer, which imports successfully.

The original 11 temporary mutations were detected behaviorally: one-page pagination, duplicate fetches, ignoring the timer deadline, ignoring cancellation, disabling automatic sync after cancellation, accepting malformed archive HTML, skipping SGF validation, disabling the daily sweep, failing to clear login-needed state, omitting Keychain save, and removing the desktop entry. Ten final mutations checked the revised implementation: ignoring the cap, serializing the concurrent batch, aborting after a bad game, removing the Games action, ignoring search text, skipping older failed retries, allowing a sync after startup shutdown, duplicate fetches, ignoring missing files, and including the session token in game identity. Every mutation caused an outcome assertion to fail and was restored before final checks. Final mutation logs are in ignored `local/pandanet-mutation-*.log`.

### Authenticated and native evidence

The user signed into the Pandanet website and the native preview locally, then confirmed that the native download started. The initial build saved 34 actual originals and remembered the login preference. Its generic invalid-SGF failure could not be reconstructed because that body was discarded. Retrying the next missing record through the authenticated browser returned a valid 229-move SGF, which passed the public Review import/replay check using temporary databases. This supports retrying transient responses; it does not prove the original response's exact cause. Browser inspection also verified a second archive page, matching record identities across independent sessions, and a session-bearing SGF URL working without cookies.

The disposable macOS Keychain test saved, reloaded, updated, and deleted its own test item. It does not inspect the user's password. UI integration tests sign in, remember the login, keep review navigation and variation creation usable while HTTP is gated, then open a synced game. The Games test filters two records by date, selects the intended record, and checks the loaded SGF and intact main line. An optional GPU render of that synthetic library was inspected; the interaction assertions, not the screenshot alone, establish behavior.

A six-game live download spot check used the same authenticated archive links and fresh temporary stores for each mode:

| Mode | Elapsed | Imported games | Total SGF bytes |
| --- | ---: | ---: | ---: |
| Serial with the original one-second spacing | 12.244 s | 6 | 19,871 |
| Two concurrent transfers, no artificial spacing | 1.807 s | 6 | 19,871 |

The games contained 50–260 moves. This measures HTTPS downloads, SGF validation, and local persistence for that sample; authenticated listing was supplied by a localhost fixture and excluded. There was one run per mode, with serial first, so server/cache/network effects may contribute. It is evidence for this spot check, not a promised general speedup or optimal rate. The bounded-overlap integration test separately establishes concurrent behavior without a timing assertion. Live HTML/SGF responses and session URLs remain outside Git.

Reproduce the focused checks and optional native checks:

```sh
cargo test --test pandanet --test pandanet_background --test pandanet_ui
# macOS login Keychain; creates only a disposable test item and may prompt for access.
cargo test --test pandanet_keychain -- --ignored
# Private SGF downloaded through an authenticated Pandanet session; input is read-only.
KATASTRO_PANDANET_SGF=/path/to/private/game.sgf cargo test --test pandanet_live live_pandanet_download_imports_and_replays -- --ignored
# Optional synthetic GPU preview; requires a working wgpu adapter.
KATASTRO_PANDANET_UI_PREVIEW=local/pandanet-library.png cargo test --test pandanet_ui games_library_filters
# Live benchmark: private HTML with exactly six authenticated SGF links, whose session must still be valid.
# This downloads that six-game sample twice. Do not commit the HTML or URLs.
KATASTRO_PANDANET_ARCHIVE_HTML=/path/to/private/archive.html KATASTRO_PANDANET_USERNAME=your-account cargo test --test pandanet_live live_download_batch_compares_serial_pacing_with_two_parallel_transfers -- --ignored --nocapture
```

The HTML archive is an undocumented interface. Controlled fixtures cannot guarantee future compatibility with Pandanet; the authenticated checks above supplement them. Real KataGo and AppKit sheet checks were not rerun for this sync/library change; their existing prerequisites and explicit invocations above remain applicable.

Final automated checks passed: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (103 passed; 12 opt-in tests excluded by default). The disposable Keychain test also passed explicitly. The release bundle at ignored `local/Katastro.app` was rebuilt and passed `codesign --verify --deep --strict`. The rebuilt app migrated the existing sync configuration to the 200-game default and requested macOS Keychain access for its changed local signature.

After the user granted the rebuilt app Keychain access, native automatic sync resumed from the existing 34 records and completed at exactly 200 games. The sync index recorded a completed check with zero failed records, and all 200 local SGFs matched their stored SHA-256 values. No password was retrieved by diagnostic tools or written into repository artifacts.


## Sortable Pandanet library table (2026-11-12)

The library now presents one field per column: date, White, White rank, Black, Black rank, winner, and win condition. Users can sort each column in either direction, resize the columns, search normalized result text, and click a row to open its game. Newest-first is the default; ranks order by Go strength and point margins numerically. Resignation/time wins and unrecognized result text remain readable. This uses metadata already stored by sync; it requires no re-download or database migration.

The observable benefit is comparing games by a chosen field and opening the intended record after sorting. Plausible regressions include cosmetic headers that do not reorder rows, alphabetical ordering of 10.5 versus 2.5 points or 10k versus 2k, combined name/rank cells, and click handlers still using the original unsorted row index. The new `library_table_sorts_every_column_and_opens_the_correct_game_after_filtering` integration test was written and run first: it failed because the real UI had no **Sort by Date** action. After implementation it verifies all seven columns in both directions through actual header clicks, rank/margin ordering, separate aligned player cells, winner/condition text, fallback text, filtering by the normalized **Resignation** label, and opening that row's actual SGF with its frozen main line. Existing sign-in, non-blocking sync, library search, and direct-opening UI tests also pass.

A synthetic GPU render was inspected for table layout, readable text, and the active direction marker. The interaction outcomes establish behavior; the render supplements them. Reproduce the focused check and optional render (the latter requires a working wgpu adapter):

```sh
cargo test --test pandanet_ui
KATASTRO_PANDANET_TABLE_PREVIEW=local/pandanet-table.png cargo test --test pandanet_ui library_table_sorts_every_column
```

Seven targeted mutations each produced a behavioral failure: ignoring the selected column, preventing direction reversal, sorting point margins as text, sorting ranks as text, replacing resignation with an incorrect condition, opening the original first record instead of the clicked sorted record, and keeping player/rank text combined. All mutations were restored. Logs are under ignored `local/pandanet-table-mutation-*.log`.

Final verification passed: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (104 passed; 12 opt-in tests excluded by default). The optional synthetic GPU table render also passed and was inspected. The optimized bundle at `local/Katastro.app` was rebuilt and passed `codesign --verify --deep --strict`. Native Keychain, live Pandanet transfers, real KataGo, and AppKit file-sheet checks were not rerun for this display-only change.


## Compact ranks, win markers, and library resizing (2026-11-13)

The table now has five sortable columns, with ranks directly beside the White and Black player names. Player columns retain name-based ordering. A small gold vector trophy before the date marks wins by the synced account, whether that account played White or Black. Losses and unknown outcomes get no trophy. The compact marker and inline ranks take inspiration from the user's supplied OGS game-history page, inspected read-only; no profile or game content was copied into fixtures. The table now fills the available vertical space when the library window is resized, including with sync settings open. This supersedes the separate-rank-column layout above.

The existing public UI integration test was updated first and failed because separate rank headings remained. A subsequent pre-implementation run found zero win markers instead of two. The strengthened test now asserts combined name/rank cells, all five sortable columns in both directions, visible gold trophy geometry on the correct two rows, no markers for losses/unknown results, normalized search, and opening the intended actual SGF after sorting/filtering. The new resize integration test first reproduced the fixed-height restriction: dragging the window left its height and 12 visible rows unchanged. It now verifies a stable initial size, performs an actual pointer drag on the resize corner, observes more visible rows (8 to 20 in the checked run), opens settings without restoring the old 240-pixel cap, and opens a newly exposed game through the existing review worker. Screenshots of the synthetic compact and enlarged views supplement those outcome checks.

```sh
cargo test --test pandanet_ui
# Optional GPU renders require a working wgpu adapter; all content is synthetic.
KATASTRO_PANDANET_TABLE_PREVIEW=local/pandanet-inline-trophy.png KATASTRO_PANDANET_TALL_PREVIEW=local/pandanet-height.png cargo test --test pandanet_ui
```

Four temporary mutations were detected by behavioral failures: hiding inline ranks, putting trophies on non-wins, making the painted trophy invisible while retaining its accessible label, and restoring a 400-pixel body cap. All were restored before final checks. `cargo fmt --all --check`, strict workspace Clippy, and `cargo test --workspace` passed (105 tests; 12 opt-in checks excluded by default). Synthetic GPU views were inspected; native Keychain, live Pandanet transfers, real KataGo, and AppKit sheets were not rerun for these UI changes.

The pre-push credential audit used local Gitleaks 8.30.1 with redaction and allow-comments disabled, scanning all reachable Git history and an isolated copy of all 51 tracked working files plus commit messages. Both scans reported zero findings. A separate inspection of all 165 existing historical blobs checked Pandanet session-bearing URL literals, literal login-form passwords, embedded URL credentials, and private artifact paths. The only matches were explicit synthetic fixture values; no captured game files, archive responses, SQLite databases, private keys, or client packages were tracked in any revision. The outgoing login code reads credentials at runtime from Keychain or local UI input; diagnostic tools did not retrieve the real password. Audit reports and screenshots remain in ignored `local/`. The final committed tree and history are scanned again immediately before pushing.

The optimized `local/Katastro.app` bundle was rebuilt and passed `codesign --verify --deep --strict`.


## Organization and duplication audit (2026-11-13)

This behavior-preserving cleanup follows the library refinements. The audit identified repeated Pandanet desktop setup, duplicated settings serialization and SQL in the worker, the 1,417-line rendering module, and repeated caption, chart conversion, group-outline, and table-cell formatting code. Shared test setup preserves the individual HTTP fixtures, input sequences, synchronization, and outcome assertions. Review now encapsulates settings persistence and its database connection; private board/chart/sidebar/tree modules separate rendering responsibilities. Existing public entry points, database formats, UI identifiers, drawing order, and sync policy are retained. No engine protocol or Go-rule changes were needed.

Relative to `53c08a8`, Rust source falls from 5,447 to 5,430 lines and tests from 7,942 to 7,847 lines: 112 fewer lines overall, including new imports for module boundaries and a stronger assertion that a restarted worker restores the saved engine path instead of its fallback. No tests or outcome assertions were removed. Counts include blank lines and all `.rs` files below `src` and `tests`; this is maintainability evidence, not a performance claim.

The 14 worker/cache integration tests pass before and after settings consolidation. Independently redirecting engine and profile reads to a missing key makes the public restart workflow fail its saved-path or cached-coverage assertion; both mutations were restored. The 44 board/chart/group-strength/library UI tests also pass after extraction and simplification. These refactors retain existing behavior and its prior red/green evidence; the added settings assertion passes against both implementations.

Counterfactual checks also removed inline rank text, dropped zero-valued chart assessments, and replaced group-outline contrast halos with foreground strokes. Each caused its existing interaction/painting outcome test to fail. All three mutations were restored; the logs and mutation summaries remain under ignored `local/`.

Final checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass (105 tests; 12 opt-in tests excluded). `cargo check --no-default-features --lib` also passes, confirming that the core still builds independently of the desktop. The optimized app was rebuilt with `scripts/package-macos.sh` and passed `codesign --verify --deep --strict local/Katastro.app`. Real-engine, native-dialog, live-login, Keychain and GPU snapshot checks were not rerun for this refactor; UI outcome checks use actual egui input and inspect painting commands without GPU timing assertions.

The pre-push audit again scans all reachable history, exported committed files, and commit messages with Gitleaks 8.30.1 using redaction and disabled allow-comments. The staged 55-file tree and preceding 19 commits reported zero findings; project-specific checks found no session-bearing literals other than synthetic fixtures, embedded URL credentials, or private game/database/key artifacts in history. The final commit and its complete history are rescanned before pushing. Reports remain under ignored `local/`.


## Replenished analysis queue (2026-11-13)

Completed positions now free engine capacity without waiting for an entire batch. Compatible main-line positions still share queries; capacity counts unfinished turns, and variations can refine alongside deeper foreground work. Selection cancels only the affected turns and earlier foreground work. A selection below 64 visits also retires cheap background work targeting at most eight visits; deeper peers survive, except for one turn reclaimed when all eight slots are occupied. Quick foreground refinement and the first reusable 64-visit pass take precedence over admitting deeper replacement work. The worker fills available slots in one dispatch and validates unsupported positions once at startup. Engine configuration bytes and cache identities are unchanged.

Observable benefits are durable progress past a slow position, progress on independent variations during deeper foreground analysis, and retaining useful work while navigating. Two initial controlled-engine integration tests failed before implementation because no further work was supplied while a request remained unfinished. Both now drive the public worker through explicit loopback barriers, real SGF parsing and temporary SQLite stores; later positions and independent branches reach the cache, canceled 4,096-visit replies are rejected, and reopening restores the correct results, variations, board and selection. A third worker test initially fails because main-line slots are not coalesced; it now verifies cancellation of just one turn of a shared query and persistence of the other six turns plus the replacement selection. Branch cancellation explicitly checks the engine turn number rather than the unrelated tree node ID.

Public Review/scheduler tests also establish the priority boundaries. They first fail when quick selection admits replacement competitors, when deepening starts before the first reusable pass completes, and when cheap superseded work remains accepted. The passing tests preserve existing peer results, restore full capacity afterward, reject streamed-only completion of the first pass, and verify durable results on reopen. A supplementary full-queue scenario reclaims one position and completes the other seven. Nine temporary mutations were detected and restored: restoring the batch barrier, duplicating pending work, canceling all peers, omitting the foreground slot, admitting quick-refinement competitors, deepening prematurely, retaining cheap competitors, disabling coalescing, and canceling a whole shared query.

Final checks pass: `cargo fmt --all --check`, strict workspace Clippy, `cargo test --workspace` (112 passed; 14 opt-in checks excluded), and `cargo check --no-default-features --lib`. All three opt-in tests in `tests/engine.rs` and `live_fox_analysis_and_cache` pass against KataGo 1.18.2 / Metal with the b10c384h6nbttflrs model. These cover real policy/ownership output, refinement through 256 visits, ranked-suggestion persistence, komi, and cancellation of one turn while the other turns complete. The optimized app was rebuilt with `scripts/package-macos.sh` and passed `codesign --verify --deep --strict local/Katastro.app`. The running app was not restarted by the agent.

The [real-engine workload](performance.md) compares the previous scheduler at `df4f018` with this implementation on an Apple M3. Two private 19×19 game prefixes contain 97 positions each; a second phase adds 24 legal variations and makes eight selections. Each case uses fresh temporary stores and a warmed engine. Engine/model/configuration profiles and source hashes match. The user's independent analysis was paused, and no compilation ran during measurement. There is one measured run per version per game, so these results demonstrate this workload rather than a statistically established or hardware-wide speedup. Original SGFs and raw artifacts remain private.

| Case | All main-line positions at 64 visits (before → after) | All 24 variations at 64 visits (before → after) |
| --- | --- | --- |
| A | 63.54 s → 61.72 s | 29.10 s → 21.72 s |
| B | 73.59 s → 60.51 s | 21.12 s → 21.86 s |
| Mean | 68.57 s → 61.11 s | 25.11 s → 21.79 s |

Initial chart coverage averaged 2.40 s before and 2.42 s after. Across the 16 selections per version, first-estimate latency had a median of 38 ms before / 37 ms after and a maximum of 97 ms / 46 ms. Selected 64-visit latency had a median of 0.80 s / 0.72 s and a maximum of 1.80 s / 2.19 s. These are worker-snapshot timings, not displayed-frame timings. The longer worst-case refinement is a retained-work tradeoff; the first estimate remains available while search proceeds. Variation coverage improved in one case and regressed slightly in the other. Coarse system-wide GPU counters were recorded locally but do not prove saturation or maximum utilization. An earlier individual-query prototype did not establish an overall benefit; retaining coalesced main-line queries is part of the final implementation.

The pre-push credential audit uses Gitleaks 8.30.1 with redaction and disabled allow-comments on all history, an isolated export of the complete staged/committed tree, and commit messages. Project-specific checks also reject embedded URL credentials, unexpected Pandanet session literals, and private game/database/model/key artifacts in history. The staged 58-file tree and 21 preceding commits reported zero findings. Diagnostic tools did not retrieve login credentials. The final committed tree and complete history are rescanned immediately before pushing; reports remain under ignored `local/`.

## Lighter evaluation curves (2026-11-13)

Both score and winrate charts use thinner strokes: the played/shared line is 1.5 points (previously 2.0), the highlighted variation is 2.0 (2.5), and the dimmed continuation is 1.0 (1.5). The observable benefit is less visually heavy curves while retaining their emphasis and navigability.

The existing pointer-navigation integration test was strengthened before production changes and failed on the rendered 2.0-point score curve. It now checks visible stroke widths in both charts, clicks highlighted and dimmed assessments to select the correct positions, and checks the full played-game curve after navigation. Independently restoring each of the four former stroke widths makes the test fail; all mutations were restored. A synthetic GPU preview was rendered and inspected with `KATASTRO_CHART_PREVIEW=local/thinner-charts.png cargo test --test ui variation_charts_dim_only_the_original_future_and_highlight_the_saved_continuation` (requires a working wgpu adapter).

Formatting, strict workspace Clippy and the full workspace suite pass (112 tests; 14 opt-in checks excluded). The macOS bundle was rebuilt and passed strict code-sign verification. Real-engine and live-login checks were not rerun for this presentation change.

## Library training with a 1-dan opponent (2026-11-13)

The application now finds lost leads in the synced library, runs a blind five- or ten-move attempt, reports reductions in cumulative losses on the player’s own moves against the recorded continuation over the same ply window, and offers retry or reveal. Revealing produces up to three plausible legal lines, selectable through explicit buttons in the normal reviewer. Originals and their main line remain intact. [The training policy](training.md) documents thresholds, model calibration, storage, cancellation, and current limitations.

Public `Trainer` integration tests use real SGF parsing and temporary review/cache databases. Their initial pre-implementation run found no playable exercise, no opponent request, and no grade. The real-engine test initially rejected `rank_1d` because no HumanSL model was loaded. The worker test initially could not prepare a session. Real UI tests first failed because the training entry and Start controls were absent; a later line-selection test failed because no exploration button existed. Cache-budget reuse, reopening completed exercises, player-scoped progress, and clearing training evaluations each had an observed behavioral failure before their fixes.

The tests cover both player colors, hidden future moves/comments, exact-budget cache reuse and model identity, blind retries, matching-ply grading after two passes, strict rejection of an attempt rescued by an opponent blunder, proportional HumanSL sampling and illegal-move filtering, canceled/partial replies, legal plausible-line filtering, unchanged original SGFs, persistent review exploration, and completed progress surviving cache eviction. Controlled subprocess tests return screening results in reverse order and cancel a pending opponent. Local HTTP fixtures verify atomic model installation, offline reuse, and rejection of a corrupted download. Real pointer input plays an attempt, retries, gives up, selects a suggested line, and returns to the exercise position.

Thirteen initial temporary mutations produced behavioral test failures: bypassing confirmation, using Black's perspective for White, exposing the original document instead of its prefix, ignoring the strict mistake guard, always sampling the first policy move, admitting weak lines, ignoring the completed-exercise opt-in, dropping board input, bypassing download integrity, sharing progress across player names, disabling cache eviction, omitting the HumanSL model, and dropping saved exploratory branches when repeating an exercise. All were restored. Mutation logs and the synthetic GPU previews are in ignored `local/`; screenshots supplement outcome tests.

The explicit real KataGo/HumanSL compatibility check passed: rank-1d policy probabilities and normal 512-visit multi-move analysis share one persistent process. A separate complete real-library check found an exercise among the user's recent local records, played and graded an attempt, revealed legal lines, and verified every input SGF hash was unchanged. It read the configured account name without accessing login credentials and used temporary training databases. The final cumulative-grading functional run took about 244 seconds on this machine; it is not a performance comparison. Both real checks and the optional GPU-preview invocation have documented prerequisites in `training.md`.

Final verification passes: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (133 passed; 16 opt-in checks excluded), and `cargo check --no-default-features --lib`. The real HumanSL protocol check also passes after restoring its mutation. The optimized macOS bundle was rebuilt and passed `codesign --verify --deep --strict local/Katastro.app`. The official opponent model was verified and installed in the application's model directory; the running app was not restarted.


The final grading policy uses the sum of negative changes on the player's own moves, superseding an earlier endpoint comparison. Two regression cases first failed behaviorally: clean cumulative improvement was rejected when the recorded opponent had restored the lead, while five small mistakes were incorrectly accepted when AI replies gave the losses back. Both now produce the intended grades. Tests also assert exact own-move totals with an opponent that worsens the position, ensure later player gains cannot cancel earlier losses, accumulate winrate and score independently, and exclude recorded mistakes beyond an early two-pass finish. The major-mistake test has an improving cumulative total and explicitly distinguishes the strict setting from its opt-out.

Additional temporary mutations include opponent-caused drops, use signed changes instead of nonnegative loss independently for each metric, count only the first player move, and grade the full planned window after an early finish. The strict-guard mutation is checked again against the strengthened cumulative-loss case. The UI report names the two loss totals and the reduction, rather than reporting an endpoint gain.

## Fluent training turns (2026-11-13)

The board retains its brightness and position while the opponent thinks, with text status instead of a per-move spinner. The next turn opens on the correlated HumanSL reply, independently of pending grading searches. During the player's turn, grading uses at most seven of eight analysis slots so the next opponent request can start; searching and final grading retain all eight. The report still waits for complete before/after evaluations and uses the same cumulative own-move loss criteria.

Before implementation, a public `Trainer` integration test with real SGF parsing and temporary databases failed because the phase stayed `Opponent` after an AI reply with grading held. A real pointer-input test failed because the rendered board became half transparent. The passing tests now complete all five turns with evaluations withheld, exercise an accumulated grading backlog, return results out of order, and verify the final loss totals. Pointer input checks unchanged board bounds/color, no opponent-turn spinner, blocked extra clicks, and a playable next turn. A controlled engine subprocess independently verifies that the second move reaches HumanSL before the first move's evaluation completes, then cancels the pending opponent.

Five temporary mutations were detected and restored: reinstating the grading gate, removing the reserved slot, fading the board, restoring the per-move spinner, and allowing extra clicks. Formatting, strict workspace Clippy, the full workspace suite (135 passed, 16 opt-in checks excluded), and a build of the library without GUI features pass.

The complete real-library flow passed with KataGo 1.18.2 (Metal), the normal b10c384 model and the official b18c384 HumanSL model: five moves, a complete report, legal revealed lines, and unchanged source SGF hashes. A separate before/after measurement compared the committed `Trainer` at `5132298` with this implementation using the same five recent 19×19 games and the same screening-only cache (no grading results). Review analysis was paused and the two runs were sequential. The four non-final turns produced these worker-snapshot timings:

| Metric | Before | After |
| --- | ---: | ---: |
| Median player move → next playable turn | 10.95 s | 1.80 s |
| Median wait after the AI reply | 10.38 s | 0 ms |
| Final reply → completed report | 49.11 s | 81.29 s |

The final row is one observation per version. Automated input plays immediately, so unfinished grading accumulates at the end; the change removes that work from the per-move interaction, without reducing evaluation budgets. The complete seeded checks took 112.09 s and 108.11 s respectively. These are single stochastic attempts, not a claim of faster engine throughput or displayed-frame latency. An earlier run overlapped review analysis and is excluded from the comparison. Logs, the cache seed, and mutation evidence remain under ignored `local/`. The timing invocation and optional seed are documented in `training.md`.

The synthetic GPU preview was rendered and inspected using the documented `KATASTRO_TRAINING_PREVIEW` invocation; `thinking.png` shows the unchanged board brightness without a spinner. The optimized macOS bundle was rebuilt and passed strict code-sign verification.

## Prepared training library, next problem, and comparison reports (2026-11-13)

Training candidates now persist in the analysis database. The review worker prepares the synced library while no game is open, using its existing normal-model process, and yields on pause, opening a game, or entering training. Complete durable review passes at 512 visits or more also populate the index from cached values, with refresh after complete fourfold-deeper passes. Ready candidates across the chosen library take priority over an unprepared newer game; completed negative scans are remembered. Clearing analysis invalidates both the position cache and candidate catalog while preserving attempt history.

Every completed attempt and exploration view has **Next problem**. It excludes the current position for the session, including with completed exercises enabled, without marking a skipped failure complete. The report overlays the attempted and recorded score/winrate curves from the player's perspective through the final reply. Both players' moves appear in the charts; the grade still uses only negative changes caused by the player. Retry hides the comparison again.

Behavioral failures were observed before implementation: a prepared candidate still waited behind an unreviewed game; deeper completed review results caused duplicate confirmation requests; idle discovery and review-to-catalog propagation never began; Next problem was missing; report comparisons contained zero points and the UI lacked both graphs. A separate stale-reply regression first fabricated a candidate in a new preparer because request IDs were reused.

The passing integration tests combine real SGF parsing, temporary SQLite stores, application commands, controlled engine subprocesses, and pointer input. They cover persisted positive/negative discovery, partial catalogs, all candidates in a game, horizon filtering, cache eviction and explicit invalidation, changed player color/position/model, refresh from newer deep analysis, rejection of transient and canceled results, pause/resume and review priority, next navigation after pass/fail/exploration, failed-problem eligibility in a later session, both chart perspectives, complete endpoints and early finishes, visible overlays, and blind retry.

Fourteen temporary mutations were detected and restored: bypassing prepared candidates, ignoring negative scans, sharing candidates across player colors, preferring stale exact-budget evaluations, reusing request IDs, repeating skipped failures, disabling idle discovery, disabling review indexing, indexing transient results, keeping discovery alive after pause, omitting the chart endpoint, using Black's perspective for White's comparison, hiding the attempt overlay, and removing Next problem. The pause test was strengthened after a snapshot-only assertion let a mutation escape: it now releases canceled replies through the real subprocess and verifies that resumed preparation starts correctly with a new request identity.

The explicit real background-preparation check passed with KataGo 1.18.2/Metal and the normal b10c384 model on the private recent-library corpus. From an empty temporary cache, the first ready 19×19 exercise took **139.614 seconds** to discover; opening that prepared candidate in a fresh application-layer session took **10 ms**, needed no discovery request, and accepted a legal first move. This measures preparation cost versus cached-start latency, not reduced engine work or displayed-frame latency. Original SGF hashes were unchanged; no credentials were accessed. The complete real HumanSL attempt also passed, including equally sized complete comparison curves, grading, legal revealed lines, and unchanged inputs. Its seeded functional run took about 97 seconds; it is not a performance comparison.

Discovery persistence and mining are grouped in `training/catalog.rs`, review-worker coordination in `worker/discovery.rs`, and report plotting in `training/view/charts.rs`. The synthetic GPU report preview was rendered and inspected; it complements the input/data assertions. Formatting, strict workspace Clippy, the full workspace suite (**147 passed, 17 explicit opt-in checks excluded**), and the library build without GUI features pass. Real-check prerequisites and invocations are documented in `training.md`. Private caches, SGFs, previews, timing logs, and mutation reports remain under ignored `local/`.

## Numbered training exploration (2026-11-13)

Explored lines now label surviving stones with move numbers starting at 1 after the exercise position. The anchor remains fixed while navigating or adding branches. Earlier stones remain unnumbered; passes count, captures remove labels, comments do not count, and setup replacements are unnumbered. Leaving exploration or opening a document clears this transient display context. The existing rules replay computes the board and labels together on the review worker, without another replay on the UI thread or persisted SGF annotations.

Before implementation, a public-worker integration test failed because the first move after the anchor had no number. A real desktop interaction test separately failed because **Explore line 1** painted no number on its first stone. The passing tests exercise actual button and board input, relative numbering on both colors, last-move-ring suppression, previous-move navigation, added branches, return to the exercise position, and leaving exploration. Worker checks cover passes, capture/reoccupation, unrelated branches, comment/setup nodes, original main-line preservation, autosaved variations after reopen, and unchanged source bytes.

Nine temporary regressions were detected and restored: omitted desktop anchor, missing painted numbers, overlapping last-move ring, incorrect starting offset, passes omitted from the count, retained captured-stone labels, retained setup-stone labels, failure to clear on open, and failure to clear on return to review. Logs remain under ignored `local/numbered-*`. Formatting, strict workspace Clippy, the full workspace suite (**150 passed, 17 explicit opt-in checks excluded**), and the library build without GUI features pass. The optional GPU-rendered desktop frame was inspected; its invocation and prerequisites are documented in `training.md`. This changes no engine protocol or grading policy; the real-engine performance checks were not rerun for this display feature.

## Earlier training preparation and independent report completion (2026-11-13)

Idle preparation now caches the recorded comparison window for each candidate, including candidates in existing catalogs. A new exercise queues any missing window before play, and ten-move exercises extend the default five-move preparation. Newly played positions outrank queued prefetch while HumanSL keeps its reserved slot. The final AI reply queues its endpoint immediately. Pass/fail depends on complete before/after evaluations for the player's moves within the actual horizon; chart endpoints and preparation beyond an early finish do not block it. Grading retains its 512-visit requested budget, cumulative-loss criteria, and strict major-mistake guard.

Incomplete comparison curves contain evaluated prefixes, with a quiet status and a fixed move axis. Completed endpoints update the same saved attempt and cannot change its grade. Retry and Next cancel pending engine work before the new attempt; stale replies cannot reveal old results or alter the new board. Grading/report construction is grouped in `training/grading.rs`. Readiness checks run after commands and replies, avoiding position replay on every idle worker poll.

Before implementation, public-application tests failed because the recorded window was absent before play, the final endpoint waited behind another search, and pending chart endpoints prevented a report. The UI test separately failed because incomplete charts were not identified. A controlled engine subprocess demonstrated that Retry submitted another request without canceling unfinished chart work. Passing tests cover persisted preparation across restart, existing-catalog backfill, five-to-ten-move extension, preserved deeper review values, attempt priority, out-of-order/unfinished replies, early two-pass grading, blind retries, one-row report updates, actual report controls and plotted prefixes, and cancellation on both Retry and Next.

Thirteen temporary regressions were detected and restored: omitted foreground or background prefetch, skipped existing-catalog preparation, carried discovery-budget aliases into grading, reversed attempt priority, delayed final-endpoint requests, restored the global queue gate, omitted late chart updates, inserted duplicate reports, fixed preparation to five moves despite a ten-move selection, omitted cancellation, hid pending-chart status, and rescaled the move axis on completion. Logs remain under ignored `local/grading-*`. Formatting, strict workspace Clippy, the full workspace suite (**160 passed, 18 explicit opt-in checks excluded**), and the library build without GUI features pass. The GPU report preview with pending endpoints was rendered and inspected. Real-engine benchmark prerequisites and the repeatable private-fixture procedure are documented in `training.md`.

The controlled real-engine comparison used the implementation at `c1c3949` as the baseline, KataGo 1.18.2/Metal, the normal b10c384 model and official b18c384 HumanSL model. Both versions used the same private 19×19 exercise, seed cache, and replayed five AI replies. Final position hashes matched in all four runs and the original SGF hash was unchanged. Normal evaluation requests retained the 512-visit budget. Each attempt used a fresh engine; preparation reused only SQLite results, not a previous process's neural-network cache. Runs were sequential with no other KataGo or compilation work active.

| Preparation before the attempt | Previous: final AI reply → grade | Updated: final AI reply → grade | Updated: final AI reply → full charts |
| --- | ---: | ---: | ---: |
| Candidate indexed; comparison not prepared | 75.94 s | 72.30 s | 75.87 s |
| Background preparation allowed to complete | 107.17 s | 49.45 s | 49.73 s |

The updated preparation took **35.53 seconds**, evaluating nine missing recorded positions; ten attempt positions remained to evaluate during play. The previous preparer did no window work, leaving all nineteen evaluations to the attempt. Total normal evaluation work stayed at nineteen positions in both versions, plus five HumanSL requests. This demonstrates moving reusable work into idle time and releasing a grade independently of chart completion, not faster engine throughput. These are single observations per mode/version on one exercise, with substantial baseline variability; the benchmark plays immediately at each turn, allowing almost no human thinking time for overlap. Early stochastic-line runs and an interrupted run were excluded. JSON results, private fixtures, and logs remain under ignored `local/`.

The separate real training-client flow passed with stochastic HumanSL replies: five player moves, a grade, completed report curves, and legal revealed lines, with original SGF hashes unchanged. This functional run took 167.40 seconds and is excluded from the controlled timing comparison. The macOS release bundle was rebuilt and its code signature verified.

The optimized macOS bundle was rebuilt and passed `codesign --verify --deep --strict local/Katastro.app`. The staged 72-file tree and all 26 preceding commits/messages passed Gitleaks and the project-specific private-artifact/session checks with zero findings. The committed tree is rescanned before updating the scheduled push's pinned revision, and the scheduled job audits it again before delivery.

## Score-only training (2026-11-13)

Training now selects the player's moves that lose at least 5 score points, including positions where that player was already behind. The coarse screening pass admits 3-point losses for confirmation; confirmed exercises require the inclusive 5-point threshold. Candidates are ordered by screened point loss. Passing requires at least 3 points less cumulative loss on the player's own moves; with the default guard, no individual move may lose 5 points or more. Opponent changes and later gains never cancel those losses. Suggested lines use score proximity alone, and reports store and display points with one overlaid score chart. Normal review retains its winrate analysis.

Discovery and progress identities now include the score-policy version. Old positive and negative catalogs and winrate-based completions cannot control new exercises; historical attempts and generated reviews remain stored. Compatible position analysis remains reusable, and restarting preserves new discovery results without duplicate requests.

Before implementation, six public-application integration tests failed on eligibility, the 4.99/5-point boundary, candidate ordering, grading, suggested lines, and legacy cache/progress behavior. Three actual UI tests separately failed on the old policy text and winrate reports. Passing coverage includes both player colors, losing positions with flat winrate, conflicting winrate/score changes, the 3-point passing boundary and 5-point guard, score-only persisted reports, and hidden charts during blind retries. Existing cumulative-loss, opponent-blunder, exact-budget cache, background preparation, out-of-order reply, partial report, navigation, and original-game preservation checks continue to pass.

Twelve temporary regressions were detected and restored: sub-five confirmation, an exclusive five-point boundary, positive-lead and winrate gates, reversed candidate ordering, a relaxed passing threshold, a three-point guard, a missing guard, stale catalog and progress versions, restored winrate filtering for suggested lines, and a restored winrate report row. Evidence remains under ignored `local/score-*` files. Formatting, strict workspace Clippy, the full workspace suite (**166 passed, 18 explicit opt-in checks excluded**), and the library build without GUI features pass. Synthetic GPU previews passed and the score-only report was inspected. The real KataGo/HumanSL protocol check passed with KataGo 1.18.2/Metal and the b10c384 normal and official b18c384 HumanSL models; explicit invocations and prerequisites are in `training.md`.

The complete real-library training-client check also passed: discovery under the new policy, five player moves against HumanSL, a grade, completed score curves, legal revealed lines, and unchanged source SGF hashes. It used temporary databases and a private screening-only cache; no credentials were accessed. This was a functional check, not a latency comparison. The macOS release bundle was rebuilt and passed strict code-signature verification. The staged tree and all repository history passed Gitleaks and the project-specific private-artifact/session checks with zero findings; the committed tree is audited again before delivery.

## Application organization sweep (2026-11-13)

Reviewed the document/rules layer, persistence, analysis protocol and scheduler, review worker, desktop UI, Pandanet sync, and training. SGF decoding/export and Go rules now have explicit modules; group overlays reuse the rules layer's connected-chain traversal. Color labels and Black-relative score/ownership conversion share an implementation. KataGo decoding is separate from scheduling, and review/training use a common validated cache lookup. Review edits share clone/save/commit handling. Training separates request caching/priority, grading/report data, and revealed review-file creation, decoding each suggested variation once. Pandanet separates commands, storage, and synchronization. Desktop training transitions have their own module. The review driver's engine, refinement, and preparation phases are separate methods, and the three background clients share publish-before-repaint delivery. Training reuses the review database connection. Public import paths, serialized formats, model budgets, cache identities, and user behavior remain compatible.

The full baseline passed before implementation, including a new real-SQLite trigger test proving that failed navigation/branch autosaves leave both live and reopened documents unchanged. A training startup-error test passed before consolidating notifications and asserts that each UI wake has a queued snapshot. Existing integration tests cover persisted variations, Fox komi normalization, source preservation, ownership/score perspective, original-line layout, request cancellation, cache depth, background indexing, sync retries and privacy, actual UI controls, and full blind training/reveal flows. Temporary mutations of connected-chain membership, White's perspective, autosave rollback, root decoding, cache depth, revealed move application, and UI wake delivery were all detected and restored.

Formatting, strict workspace Clippy, the workspace suite (**168 passed, 18 explicit opt-in checks excluded**), and the no-GUI library build pass. Subsequent small notification/label simplifications passed the affected UI and worker checks. The real normal-model/HumanSL protocol and legal-PV check also passed on KataGo 1.18.2/Metal. No performance improvement is claimed; this sweep changes organization and removes duplicated logic. Private logs remain under ignored `local/sweep-*`. Module ownership is documented in `design.md`. The requested training deduplication and randomized game selection follow separately from these refactors.


## Varied training without repeated key moves (2026-11-13)

Following the organization sweep, training groups repeated misses of the same top searched move within a game. The group is scoped to game/player/profile/policy and the most recent original move played at that intersection. Next skips the whole group for the session; passing or giving up persists completion for it. A later played/captured intersection can create a new opportunity. Explicit blind Retry and Include completed exercises remain available. Different key moves remain separate, and keeping occurrences at different move numbers preserves longer-attempt eligibility. Foreground selection shuffles games, while prepared candidates still take priority over fresh discovery. Fixed seeds make integration checks reproducible; production sessions use system-seeded randomness.

The catalog version changes independently of score-only progress. Attempts gain a nullable group key in a transactional migration; their existing identities, grades, reports, and documents are preserved. Discovery maps old completions before selecting other occurrences. Cache-only review indexing defers missing key-move metadata and any affected legacy completion; idle or foreground discovery fills it at 512 visits. Newly filled metadata is reusable even alongside a deeper root-only review cache, without replacing its deeper evaluation. Preparation warms one occurrence per group, preferring enough continuation for five player moves.

Public-API tests first failed behaviorally on repeated misses, distinct key moves, persistent completion after a changed representative, and fixed game ordering. Follow-up failures reproduced legacy root/policy-only metadata, a completion at a later occurrence, mixed metadata in a partial catalog, and repeated metadata searches behind a deeper cached root. Eight integration tests now cover these cases using real SGFs and temporary SQLite databases, both player colors, foreground and prepared catalogs, retries, restart, captured intersections, continuation length, and deterministic randomized orders across multiple sessions. Existing worker/UI tests retain their interaction and grading assertions; controlled replies now include searched moves like real KataGo, and the Next UI test checks a different game without assuming a fixed order.

Ten temporary behavioral regressions were detected and restored: position-only session exclusions, position-only completion lookup, fixed game order, merging distinct key moves, merging a played/captured intersection's later opportunity, missing metadata enrichment, processing legacy completions too late, exposing a partial catalog before recovering completion groups, discarding earlier full-length occurrences, and failing to reuse enriched metadata alongside deeper roots. Private evidence remains under ignored `local/selection-*`.

Formatting, strict workspace Clippy, the full workspace suite (**176 passed, 18 explicit opt-in checks excluded**), and the no-GUI library build pass. The complete real-library training check passed with KataGo 1.18.2/Metal, the b10c384 normal model, and the official b18c384 HumanSL model: discovery, five player moves and AI replies, grading, completed comparison curves, legal revealed lines, and unchanged original SGF hashes. It used temporary databases and a private screening-only cache, with no credentials accessed. Its roughly 247-second runtime is functional evidence, not a performance comparison. Explicit prerequisites and invocations are in `training.md`.

The release macOS bundle was rebuilt and passed strict code-signature verification. Gitleaks and project-specific checks found no secrets or private artifacts in the staged tree and repository history. The final committed tree is rescanned before delivery. The four organization commits and this selection fix remain local; the earlier scheduled push was not changed or repeated.

## Configurable review depth and engine capacity (2026-11-15)

The Engine pane now exposes a review visit limit (unlimited or 64–1,048,576), parallel positions (1–32), and search threads per position (1–16). Defaults preserve unlimited / 8 / 1 behavior. Settings persist across restart, and Restore analysis defaults leaves engine/model paths intact. Saving pauses review analysis before the next Analyze action. The pane explains the tradeoffs, shows total search threads, and supports resizing/scrolling. Its implementation lives in `desktop/settings.rs`.

The scheduler retains fast chart coverage and adds the exact chosen final visit tier, including non-tier limits such as 100. Selection and new variations respect that limit; raising it reuses earlier work. Deeper cached scores survive lower caps and bounded ownership backfill. The persistent engine receives the selected position/thread counts and their product as GPU batch capacity. Idle preparation and training use the same position capacity; training's grade and opponent budgets remain fixed. One-slot training reserves its slot during the player's turn and still completes grading after play. Effort/concurrency controls preserve the previous compatible cache identity. Old settings deserialize to the historical defaults, and invalid commands leave saved settings and active analysis intact.

Before production implementation, six public-API tests failed behaviorally on capped review, capped selection, configurable refinement, engine configuration delivery, validation, and training capacity. An actual settings-pane input test failed because the controls were missing. A later failing assertion required completion status to identify the chosen limit. Passing coverage includes real SGF import and persistent variations, temporary SQLite databases, out-of-order controlled engine replies, custom-depth stopping and restart, increasing the cap, legacy settings/cache reuse, one/two/twelve-position scheduling, one-slot training, and actual UI Save/Reset/reopen actions. Controlled subprocess checks also verify capacity propagation through the review discovery worker and active training worker.

Thirteen deliberate regressions were detected and restored: omitting worker settings, omitting the exact final tier, ignoring the selected-position cap, hardcoding refinement capacity, hardcoding engine capacity, invalidating cache identity for concurrency changes, accepting invalid configuration, hardcoding the training queue, omitting active-training settings, omitting idle-preparation settings, dropping UI edits on Save, disabling Reset, and removing legacy settings defaults. Evidence remains under ignored `local/engine-settings/`.

Formatting, strict workspace Clippy, the full workspace suite (**185 passed, 19 explicit opt-in checks excluded**), and the no-GUI library build pass. A rendered settings pane was inspected. Real KataGo 1.18.2/Metal with the b10c384 normal model completed the 100-visit / two-position / two-thread check, including complete ownership and termination at the configured requested budget. The existing HumanSL protocol and legal-continuation check also passed with the official b18c384 human model. These are functional checks, not throughput comparisons. Invocations and prerequisites are in [engine-settings.md](engine-settings.md).

The macOS release bundle was rebuilt and passed strict code-signature verification. The staged tree/history and committed tree are audited for secrets and private artifacts before delivery. These changes remain local; no push is scheduled or performed by this change.

## Fox archive sync and server filtering (2026-11-15)

Fox now uses its public HTTPS record endpoints with a username alone. The default
200-game limit, two concurrent downloads, 15-minute automatic checks, immutable
originals, missing-file recovery, and retry/cancellation policy share the existing
Pandanet implementation in `archive`. Provider databases remain separate; existing
Pandanet login/storage remain usable without migration. The Games table filters
All servers / Pandanet / Fox and sorts by server as well as its existing columns.
Ranks/results come from SGF metadata, trophies use each server's account, training
setup selects the corresponding library/player, and idle discovery prepares both
accounts. Completed review indexing prefers the owning archive over a coincidentally
matching opponent name; canonical source paths are resolved on the worker.

Before production behavior was added, the new public-API test failed on the
password requirement, the UI test failed on the absent server selector, and the
controlled-engine test showed the second account still needed discovery. A further
UI test failed on ambiguous sync controls. Code review identified the opponent-name
collision; its integration test first reproduced the wrong account's index and then
passed with source ownership taking priority. These tests use actual HTTP requests
to synthetic loopback servers, real temporary SQLite/SGF storage, real egui input,
and controlled subprocess responses. Supplemental cases cover private/foreign
archives, mismatched SGF IDs, invalid SGFs with retry, and repeated pagination.

Nine temporary mutations were caught and restored: weakened history cap, disabled
reuse, skipped missing-file restoration, omitted result metadata, ignored server
filter, wrong training account, omitted second library, ignored SGF response ID,
and ignored archive ownership. The live Rust check imported and parsed all **57**
records available for the authorized account and downloaded **zero** on repeat.
A separate public-archive probe confirmed nonoverlapping pagination with the
case-sensitive `lastCode` parameter. A GPU-rendered synthetic library preview was
inspected. Private downloads/logs remain outside Git; repeatable commands and
protocol limitations are documented in [fox-sync.md](fox-sync.md).

Formatting, strict workspace Clippy, the full workspace suite (**192 passed,
20 explicit opt-in checks excluded**), and the library build without GUI features
pass. The live Fox check above is one of the separately invoked opt-in checks.
Gitleaks found no secrets in the staged tree or Git history; project-specific
checks found no private artifacts or session URLs. Real account names are supplied
through local settings/environment variables and must never be hardcoded into
tracked files or commit messages.

The optimized macOS bundle was rebuilt and passed
`codesign --verify --deep --strict local/Katastro.app`. An explicit scan for the
real account name found zero matches in staged files, all reachable Git blobs,
and commit messages. The existing app session was left running.

## Organization and simplification after Fox sync (2026-11-15)

This pass preserves application behavior.
Archive HTTP setup, response limits/status checks, and sanitized errors now have
one implementation. Startup sync uses the same dispatch/cancellation path as later
commands. The desktop library component owns named archive connections and routes
a server and its command as one value; engine-setting drafts live with their
controls. Training progress snapshots share their initialization. Repeated input
rows share rendering code, and password values zeroize themselves on drop as well
as being explicitly cleared when switching/closing the library.

The affected HTTP, background-worker, library, training, settings, and file-dialog delivery
integration tests passed before and after the refactors. A new characterization
test runs both providers through oversized SGFs and HTTP 429/503 failures, verifies
that failure messages contain no request URLs/session identifiers, and then
retries to an exact saved original. It also passed against the preceding commit,
`a9ae840`, establishing that it covers existing behavior rather than a new feature.
Sharing a Cargo target directory with that baseline checkout exposed stale build
artifacts during the first mutation trial; that trial was rejected, the baseline
checkout removed, and only this package's build artifacts cleared before retesting.

All seven fresh-build mutation checks failed as intended and were restored:
raising the response limit, accepting HTTP errors, misrouting a library command,
discarding edited engine settings, ignoring library changes, disabling startup
sync, and applying a chosen model path to the executable field.

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` (**193 passed, 20 explicit opt-in checks excluded**), and
`cargo check --no-default-features --lib` pass. Engine protocol and analysis
scheduling are unchanged; optional real-engine checks were not rerun for this pass.
GPU-rendered library and settings previews were inspected using:

```sh
KATASTRO_FOX_UI_PREVIEW=local/simplification/library.png cargo test --test fox_ui server_filter_opens_fox_original_and_training_uses_fox_account
KATASTRO_ENGINE_SETTINGS_PREVIEW=local/simplification/settings.png cargo test --test engine_settings_ui
```

These preview commands require the macOS GPU/UI environment described above.
`bash scripts/package-macos.sh` rebuilt the optimized app, and
`codesign --verify --deep --strict local/Katastro.app` passed. The running app was
left untouched. Implementation size is nearly unchanged (8,749 to 8,761 Rust
lines); the main gains are explicit ownership and fewer duplicate paths.

Before committing, Gitleaks found no secrets in the staged tree or reachable Git
history; project-specific private-artifact and session-URL checks also passed.
A case-insensitive scan for complete real account identifiers found no matches in
staged files, reachable Git blobs, or current/proposed commit messages. The scan
reads account names from local configuration without copying them into Git.

## Review persistence, engine identity, and warm resume audit

Two simultaneous reviews of the same synthetic game reproduced a lost variation when a stale session navigated or played. Navigation now updates the stored cursor, and playing a move applies it to the latest committed tree under a SQLite write transaction. The integration test verifies both sessions’ move parents, selection, frozen main line, and original SGF after reopening. Reintroducing stale-tree edits lost a node again.

Replacing a model at the configured path while paused reproduced a second failure. The retained subprocess answered for the old model while the scheduler used the new profile. Another window changing the last-used profile could also mislabel in-memory results. Independently removing each identity check restored the incorrect score. A cached training exercise also detected a model replacement before launching its delayed subprocess. Bypassing that check launched the replacement and produced the wrong diagnostic.

The file-hashing change preserves existing SHA-256 keys and bounds its read buffer to 64 KiB. A historical cache-key fixture restored the same 256-visit entry with both implementations. Deliberately omitting bytes from a chunk made that lookup fail. The release benchmark covers three private 19×19 games and temporary databases. [Measurements and reproduction](performance.md#resuming-a-fully-cached-review)

Formatting, strict workspace Clippy, the no-GUI library check, and all 197 routine tests passed. Five of the 21 opt-in tests passed in the separate real-engine suite with the normal and HumanSL models. The warm-resume benchmark also ran separately. The worker-backed UI tests continue to exercise the same interactions using a shared harness.

## Bundled macOS runtime

The default Cargo desktop build stages a pinned GitHub Release archive alongside the binary. Packaging copies it inside the app and signs the helper and the outer bundle. The release workflow builds the arm64 Metal helper from pinned sources and checks its architecture, macOS 13 deployment target, and system-library dependencies. The archive includes the normal analysis model, HumanSL model, and upstream license notices.

The package integration test uses a fresh home and a sandbox which denies network access and reads from Homebrew locations. It saves engine preferences, finishes a 64-visit review, moves the app, reopens the same cached review, and requests a real 9×9 HumanSL policy. Before bundling, the engine resolved outside the app. Persisting the original absolute bundled paths reproduced that relocation failure. A separate bootstrap test repairs missing staged files offline and rejects corrupt downloads and cached archives. Bypassing the download digest check failed this test.

The packaging regression reads the Mach-O architectures of the app and its embedded helper, executes the helper to verify the Metal backend, and verifies the signed bundle. Substituting the previous universal release reproduced the architecture failure. Repackaging also removes obsolete runtime license notices. Disabling that cleanup reproduced the stale-file failure. An unsupported macOS desktop target fails before runtime staging.

Run these checks on an Apple Silicon Mac with a working Metal device. The first build needs access to the release asset.

```sh
cargo test --test packaging -- --include-ignored --test-threads=1
```

## Human-like opponents in full games

The desktop integration test opens Play AI, selects 20 kyu and 5 dan in separate games, plays a stone on the board and inspects the analysis subprocess requests. Both games keep the correct rank and move history, discard unrelated and stale replies, sample the legal HumanSL move, accept passes, score the final position and reopen the autosaved SGF in review. A scoring fixture also exercises mixed-color borders, neutral points and single-color territory. The real-engine UI test plays White on 9×9, waits for a 5-kyu opening move, resigns and reopens the game with its rank and result.

The first UI run failed on the missing Play AI control. Scoring initially left the SGF result empty. Hardcoding the opponent profile, ignoring recent move history, or reversing komi each failed a targeted test. The signing and offline relocation checks, five opt-in real-engine protocol tests, formatting, strict workspace Clippy, no-GUI library build, and 200 routine tests passed locally on Apple Silicon.

```sh
cargo test --test play_ai
# On macOS with a working engine backend
cargo test --test play_ai -- --ignored --test-threads=1
```

## Memory during unattended review

The review worker used to queue every full-document snapshot while its UI receiver was idle. On a 201-position 19×19 game, the old worker accumulated 646 snapshots in 30 seconds. A macOS memory-pressure report from a longer session attributed 59.3 GiB to the app and 0.9 GiB to the engine.

The worker now replaces its single unread snapshot and requests a repaint when that slot first fills. The public worker integration test leaves the receiver unread through chart coverage, 64-visit refinement and pause. Its first read returns a complete paused chart, all 21 positions have durable analysis, and a later selection wakes the consumer again. Restoring the FIFO reproduced an empty chart on the first read. Restoring a repaint for every publication produced nine requests while the receiver was idle.

The opt-in release measurement used the same 201-position SGF, fresh databases, default unlimited review settings, and the bundled Metal engine for both runs. The window consumer stopped reading after the initial chart pass. macOS `vmmap -summary` reported the following physical footprints.

| Time unread | Reviewer before | Reviewer after | KataGo before | KataGo after |
| --- | ---: | ---: | ---: | ---: |
| 0 seconds | 16.2 MiB | 16.5 MiB | 765.4 MiB | 757.6 MiB |
| 10 seconds | 528.8 MiB | 22.1 MiB | 767.8 MiB | 760.7 MiB |
| 20 seconds | 737.3 MiB | 23.5 MiB | 796.1 MiB | 648.0 MiB |
| 30 seconds | 906.8 MiB | 23.6 MiB | 787.3 MiB | 454.7 MiB |

The fixed run had one unread snapshot when reading resumed. The measurements cover the review worker process and its engine. A separate launch of the signed desktop app, including the renderer, used the same game with fresh storage and no user input. At 90 seconds the old app used 731.2 MiB and the rebuilt app used 117.9 MiB.

```sh
cargo test --test analysis_queue an_unread_review
# On Apple Silicon with Metal, provide a local 19×19 main-line game.
KATASTRO_MEMORY_SGF=/path/to/game.sgf cargo test --release --test performance live_unattended_review_memory -- --ignored --nocapture
```

## Compact variation tree

In a synthetic review with adjacent one-move variations, a nested fork, and a longer overlapping line, the old layout placed the earliest short variation five rows below the game. It now shares the first variation row with later short lines. The longer line stays on one row below the overlapping alternatives. The public review tests select the corresponding board positions, reopen the saved branches, and check that a move played after the imported endpoint starts below the game.

The UI tests click coordinate and pass captions, read the number on a move at the root and on move 120 after scrolling, and distinguish setup and note nodes. They also switch between two sibling lines and verify that the gold trace reaches the shared fork. Adjacent independent variations on the same row have a visible gap between them.

Before implementation the geometry tests found the fork running down the parent column and a selected variation drawn in gray. The label tests found missing board coordinates and a bullet at the start. Temporary regressions caught by the new tests included allocating one row per fork, checking only the first column of a long line, reversing sibling order, extending row zero past the imported game, counting notes as moves, restoring the old column spacing, hiding captions or selection, and ending the highlighted trace one edge early. Each regression was restored before the final checks.

Formatting, strict Clippy, the library build without GUI features, and all 209 routine workspace tests passed. The workspace suite skipped 24 opt-in checks. The rebuilt macOS app passed strict code-signature verification. A GPU-rendered preview was inspected at double pixel density.

The preview uses a synthetic SGF and requires a working wgpu adapter. The geometry and input tests also run in the routine workspace suite.

```sh
cargo test --test review
cargo test --test ui
KATASTRO_TREE_PREVIEW=/tmp/variation-tree.png cargo test --test ui selecting_a_branch_highlights_its_route
```

### Rounded fork connectors

Each fork now curves into and out of the vertical line shared by its siblings. The UI test selects a one-row fork and a two-row fork, verifies the white stone on the board, and samples the visible gold stroke every two screen points. With the original angular connectors, the direction changed by 27.1° between adjacent samples on the one-row fork. Both forks pass with the rounded stroke. Temporarily restoring the angular connectors reproduced the failure. The GPU preview above shows both fork heights.

### Move controls in the tree header

The narrow-sidebar UI test resizes the sidebar to its minimum width and steps through an SGF annotation. The move counter, Previous and Next chevrons, and three-dot menu fit on the same row as the title. The counter stays at move one through the annotation and advances on the following stone. The worker-backed test opens the menu, uses Arrow Down and Escape with a variation available, jumps to both ends of the imported game, and plays a pass. Reopening the temporary SQLite review restores the pass under the chosen position.

Before the change, the navigation occupied a separate row and First, Last, and Pass were always visible. An initial font-based menu icon rendered as a missing glyph. The header now paints all three icons. Substituting SGF depth for move number, dropping a menu dot, sending the open menu’s arrow key to the board, and disabling the pass action each failed the corresponding test. All four mutations were restored.

```sh
cargo test --test ui variations_header
# On a Mac with a working wgpu adapter
KATASTRO_MOVE_MENU_PREVIEW=/tmp/move-menu.png cargo test --test ui variations_header_menu
```

## Training recap score scale

In a completed exercise spanning −2 to +8 points, the recap showed only zero on the vertical axis. The default grid skipped from one-point ticks, which were too close together to label, to ten-point ticks outside the visible range. The recap now chooses tick intervals based on the visible score range and plot height, labels the axis in points, and reserves space to the left of both curves.

The training UI tests read the painted tick values and verify their heights against both score curves at 900×680 and 1200×820. They also cover half-point scores, a pending comparison between −0.25 and +0.25 points, label clipping, and collisions. Restoring the original axis reproduced the zero-only scale. Removing the unit caption or rounding a 2.5-point tick to 2 also failed the checks.

```sh
cargo test --test training_ui report_
# Optional GPU render on a Mac with a working wgpu adapter
mkdir -p local/training-preview
KATASTRO_TRAINING_PREVIEW=local/training-preview cargo test --test training_ui report_
```

## OGS game sync

The desktop tests open Games → Sync settings on a fresh install and connect by username against a loopback OGS archive. They exercise manual sync, filtering, opening the downloaded original, and selecting the OGS player for training. The fixture gives Fox and OGS the same game ID and different SGFs so opening the wrong archive is observable.

The archive tests use temporary SQLite databases and parse downloaded SGFs. They cover exact account selection from similarly named players, paginated finished-game history, a recent-game limit, SGF ranks and results, retrying a failed download, and reopening a library without downloading the same originals again. An incremental check places a new public game below a page containing only ineligible games. The shared transport test exercises the OGS response-size limit and HTTP 429/503 retries.

```sh
cargo test --test ogs_sync --test ogs_ui --test desktop --test archive_transport
# Live check requires network access and an OGS username with a finished public game.
KATASTRO_OGS_USERNAME='<public username>' cargo test --test ogs_sync live_ogs_imports_one_public_game -- --ignored
```

The fresh desktop originally lacked the OGS connection. Supplying custom OGS options initially created a duplicate connection, a failure reproduced by removing provider deduplication. A 128-character Unicode username now resolves its own game, and a 129-character name is rejected locally. Reintroducing the byte-based limit prevented the valid account from syncing. Deliberately removing its startup registration or filter, requiring a password, or dropping the OGS-only selection fallback reproduced the corresponding UI failures. Accepting a prefix match or foreign game, allowing a foreign pagination link, including private or ongoing games, dropping team membership, or rejecting a one-game overlap each failed an archive check. Restoring the old metadata or incremental stop condition dropped the SGF rank or missed the next public game.

A live Rust check imported and parsed one finished game from a public OGS bot into temporary storage. OGS rejected a compound date-and-ID sort with HTTP 404. The integration uses the supported descending completion-time sort, and the fixture reproduces that restriction. [OGS API schema](https://online-go.com/api-docs/schema/)

All 221 routine workspace tests passed. The suite reserved 25 opt-in checks, including the live OGS check run separately above. Formatting, strict workspace Clippy, and strict signature verification of the rebuilt macOS app passed.

## Rank history in Games

The rank-history checks follow each archive’s configured player through games played as Black and White. They cover the 1k to 1d boundary, Pandanet half ranks, unequal intervals across a leap day, and missing or ambiguous ranks. An archive integration check advances the test clock, imports a game with a new rank, pauses syncing, and reopens the SQLite library to recover the same history offline.

The desktop check reopens synthetic libraries for all three servers, examines painted points and axis labels on their shared scale, selects an individual server, and checks the table still shows its games.

```sh
cargo test --test rank_history --test rank_chart_ui --test pandanet
# Optional image on a Mac with a working wgpu adapter
mkdir -p local/rank-history
KATASTRO_RANK_HISTORY_PREVIEW=local/rank-history/games.png cargo test --test rank_chart_ui games_overlays
```

The scheduled-sync check first failed with an empty history. Deliberately skipping rank refresh during automatic sync reproduced that failure. Ignoring the player’s White games, reversing chronology, flattening half ranks, treating missing ranks as 1k, discarding the time of day, or interpreting 10d as a professional rank each failed a rank-history test.

The first rendered layout left two fully visible rows at 1200×900. The default window height now fits the chart and at least five complete rows at that size. With two games four seconds apart, the initial axis had no visible time labels. The compact-window test now checks that the labels are distinct, visible, and separated.

Removing the connecting lines, hiding a one-game marker, ignoring the server filter, and removing the minimum time span each failed the corresponding UI check. The restored chart passed all three desktop checks.

All 226 routine workspace tests passed, with 25 opt-in checks excluded. Formatting, strict workspace Clippy, the no-GUI library check, the separate GPU render, and strict code-signature verification of the rebuilt macOS bundle passed.

### Rank history visibility

Games starts with the rank chart hidden. The desktop test opens a library with seven games, toggles **Show rank history** on and off, and counts fully visible game rows in each state. Showing the chart leaves at least five complete rows in the test window, and hiding it restores the initial row count. The test then shows the chart again and filters it to OGS.

The original UI failed the hidden-on-open assertion. Inverting the checkbox condition reproduced that failure. After restoration, all 226 routine workspace tests, formatting, strict Clippy, and strict verification of the rebuilt app signature passed.

## Review, archive and training audit

The audit removed 15 production Rust lines and 218 test Rust lines on balance. A rendered score and winrate test now checks gaps and isolated zero values on both the played game and a variation. Dropping zero-valued markers failed this test. The desktop interaction test inside the library crate still checks relative move numbers through clicks, branch navigation and reopening.

A loopback Fox rescan of 6,000 already downloaded synthetic 19×19 games (140 moves each, 100 entries per page) took a median 1,252 ms before and 755 ms after indexing game IDs once per sync. Eight debug-profile sweeps ran per version. Omitting the file check skipped a needed re-download. Bypassing the Games server filter showed a Pandanet row in the Fox view.

Training screening now ranks candidates with the point loss it already computed. On a 193-position 19×19 SGF with fixed engine replies, full-history evaluation lookups fell from 240 to 192. Reversing the sort selected move 0 instead of move 2 and failed the score-selection test.

On a fully cached 201-position 19×19 SGF, median release-build CPU time per scheduler poll fell from 31.2 to 19.4 µs. With an added variation it fell from 36.2 to 19.5 µs. Each of five paired runs took nine samples of 2,000 polls. Publishing a worker snapshot with cached ownership maps allocated 754,621 bytes, down from 1,508,561. Breaking the result handoff failed the ownership and pause/resume integration checks.

The audit suite passed 225 routine tests and five separately invoked real KataGo tests, including HumanSL. Formatting, strict Clippy and the no-GUI library build passed.

## Comeback and blunder statistics in Games

Tests seed real SGFs and temporary SQLite caches with Black-perspective point estimates. They cover a 20.00-point gain by the eventual loser, a 19.99-point gain, both player colors, a nonzero opening, and a swing confined to a variation. A recorded winner and identifiable account are required. A witnessed swing qualifies with partial coverage. Ruling a swing out requires coverage of the whole played line.

The initial classifier returned Pending for known wins and losses. Changing the cutoff to strictly greater than 20 reproduced the boundary failure. Desktop tests open existing archives with the engine offline, combine server, search and category filters, and click the matching original. Reversing the category filter hid a qualifying game. A foreground review then replaced a 20-point gain with a three-point gain. Disabling SQLite change detection left the old game in the Blunders filter. Replacing the model at the same path returned the game to Pending.

An OGS loopback sync recognized scores saved before the game joined the library. Deleting the downloaded original and syncing again exposed a stale unavailable category because the archive row itself had stayed the same. Including repaired downloads in the refresh restored the comeback using the existing scores.

All 230 routine tests passed. The five separate real KataGo checks passed, along with formatting, strict Clippy, a no-GUI build, a GPU Games render and strict verification of the signed Apple Silicon app.

## Date windows and adjustable game thresholds

The desktop integration test opens five synthetic SGFs with saved analysis and the engine offline. It selects a two-day range, rejects an invalid and a reversed date, and sets the comeback cutoff to 12 points and the blunder cutoff to 22.5. The two visible games switch categories. The current and previous periods show opposite 100-percentage-point changes. Relaunching restores the range and thresholds, and applying the 20-point defaults restores the original classifications.

The original desktop had no date selector. Separate mutations dropped the last day of a window, accepted an invalid range, used the wrong threshold or score, counted losses in the comeback denominator, reversed the comparison sign, and skipped saving the preferences. Each failed its corresponding test. Calendar checks cover leap day, year boundaries and undated records. Startup checks use real SQLite to verify that opening Games while preferences are loading preserves saved thresholds and that a damaged preference still allows opening a review.

All 236 routine tests and five separately invoked real KataGo checks passed. GPU renders covered the two-period summary and confirmed five complete game rows beneath the expanded rank chart at 1200 × 900. The profile-sensitive desktop test runs its own copy of the controlled engine. Replacing that binary after seeding the cache reproduced the expected transition to Pending.

## Recent games across time zones

A desktop test syncs a Pandanet game stamped 00:15 on the next day in Japan while **Last 30 days** is selected in Honolulu. Before the fix the open library reported one downloaded game and zero visible rows. It now displays the game at 05:15 on the local day. Reopening the same index offline restores the row and the review opens. A mutation that passed the stored server date through to the table reproduced the missing row.

SQLite fixtures check winter and summer timestamps from all three servers, date-only and undated records, and OGS finishes expressed with different UTC offsets. Two games played across the autumn clock change keep their true order in the table and rank history. The tests also align observations from three servers at the same instant and verify the local date on hover.

## Win/loss by weekday and time of day

A desktop test opens an offline library with Pandanet and OGS games either side of local midnight. It checks wins and losses from the connected player’s perspective, the hourly and six-hour views, the weekday of a date-only game, and the separate counts for missing timestamps and draws. It changes date, server and search filters, compares against the preceding week, and opens the original game on returning to the game list. A GPU render at 1200 × 900 shows both tables with their comparison columns.

The new desktop checks first failed when the time view was absent. Counting the current period as its own comparison then removed an expected drop of 100 percentage points. Disabling the hourly toggle hid the expected midnight row. Shifting the six-hour boundaries failed the calendar test. Discarding an unanalyzed game’s outcome failed an offline SGF and SQLite test where the archived result disagreed with the downloaded original.

A separate desktop test holds one SGF read open while a win and a draw are already visible. Before the loading indicator was added, it reported two games without results. The test expects one draw throughout the scan and a win rate that changes from 100% to 50% when the last result arrives.

## Games overview

The desktop tests use a saved date range, scored and unscored SGFs, and a draw. The Overview reports two wins and two losses for a 50% win rate, one comeback in one classified win, and one blunder in two classified losses. Searching for an opponent updates both comparison periods. Raising the blunder threshold above a 22-point gain removes that game from the blunder count while preserving the loss. Counting only classified games dropped the overall rate to 33% and failed the test. Reversing the player colors failed a separate test that uses an original SGF whose colors disagree with its archive index.

Rank history starts collapsed in Overview. A desktop test narrows the dates and searches among games with identical timestamps. Including the previous period added an extra point. Ignoring the search displayed the wrong latest rank. Desktop geometry checks cover chart ticks, all seven weekdays in the default overview, and scrolling down to the last hourly result with the filters and Close button still accessible.

To render the synthetic library with a Metal-capable desktop, run `KATASTRO_PLAY_TIMES_PREVIEW=/tmp/games-overview.png cargo test --test game_categories_ui wins_by_play_time`. For the expanded rank graph, run `KATASTRO_RANK_HISTORY_PREVIEW=/tmp/overview-ranks.png cargo test --test rank_chart_ui games_overlays`.

## Shared background analysis for Games and training

A controlled KataGo subprocess screens three original lines from two server accounts. Their 33 positions include a shared opening, so 32 distinct shallow searches cover the library. Before the first 512-visit reply, Games can classify a comeback, a blunder, and an ordinary game whose player names come from the archive index. Both owners subsequently open a prepared exercise. Reopening the same library reaches completion without connecting to an engine. The earlier scheduler started confirming the first game while the second server was still pending.

Worker and desktop tests hold requests open during pause, review, sync and training transitions. A new game interrupts a deep confirmation. Its late reply leaves the cached score at 64 visits. Games can show a newly classified loss over a paused review while preserving the selected move. Disabling browser visibility, ignoring manual pause or dropping the repair notification each failed their regression checks.

The separate real-KataGo library check uses a synthetic 9×9 SGF and temporary SQLite databases. Background screening completed with no review open. The saved profile, classification and all three played-line evaluations were available on reopen. Run the explicit engine checks with the model prerequisites in [the training instructions](training.md).

## Review sidebar navigation

The review layout test checks that Games, Train, and Play AI share one visible row above the file tools at 900 × 680, 1200 × 860, and 1600 × 900. It originally failed with Play AI in the footer. Desktop interaction tests click through Games to connect to a local Pandanet archive and use Play AI to start a game against a controlled engine. The chart and scrolling tests also caught an early layout that left too little height for the win-rate chart and move suggestions.

## Early statistics across the whole library

The controlled-worker test originally observed zero 8-visit requests. It now covers 31 uncached positions across three games on two servers before the first 64-visit request. Reopening after that preview resumes at 64. All three games receive that refinement before the first 512-visit confirmation. Replacing the refinement stage with a second preview caused the test to catch confirmation starting too early.

The desktop test filters for an 8-visit blunder while the deeper search is held open. The loss leaves the filter when the 64-visit scores put it below the threshold. A separate comparison test caught a mutation that hid the previous period’s provisional count. Cache and classification tests also caught stale previews after eviction and a preview opening score incorrectly treated as confirmed. Real-engine timing and reproduction instructions are in [the performance notes](performance.md#time-to-first-library-statistics).

## Navigation audit

The desktop sign-in test opens Games → Sync settings → Pandanet sync, starts a download, closes the library from its title bar, makes a review variation, and opens the downloaded game. Restoring a second Pandanet button failed that test. Dialog tests caught both duplicate Open SGF buttons on launch and an export shortcut that opened a sheet before loading a game.

The library tests exercise manual sync through the selected account’s settings and training through the selected server’s games. Returning the training shortcut to All servers or letting a game-list filter replace a draft login each failed an interaction test. Reserving an empty footer for a second close control pushed the last row away from the bottom of Overview and failed the layout check.

## Show a downloaded game in Finder

Desktop interaction tests right-click the date and result cells of a sorted, filtered game list and check that **Show in Finder** appears beside the click. Escape and an outside click dismiss the menu. Choosing the item sends the selected original’s exact path to Finder. A simulated Finder error appears in the library, and the next left-click still opens the correct review.

Before implementation the row had no menu, and before desktop dispatch the Finder adapter received no file. Sending the wrong path, allowing a dismissal click to open a review, and dropping the native `open -R` flag each failed a test. A controlled subprocess checks paths containing spaces and shell characters. The missing-original test exercises the actual macOS command.

## Stone placement sound

The desktop interaction test plays into an existing SGF continuation, creates a variation, mutes playback, and reopens the same review from a temporary SQLite database. A playback recorder counts one click per accepted stone. Illegal moves, passes, navigation, and exploring a suggested line stay quiet. Unmuting in training restores playback in review. The controlled KataGo game covers both player and opponent placements, and the trainer test covers both sides of an exercise that starts with stones on the board.

Before implementation, the review, AI game, and training tests each reported zero placement cues for a legal move. Five temporary mutations suppressed review cues, bypassed mute, skipped saving the setting, omitted the training opponent’s cue, and played sounds during line exploration. Each failed its corresponding test and was restored.

On macOS with an audio output device, run `cargo test --lib native_stone_playback -- --ignored` to exercise playback of the embedded stone audio through AppKit. This check passed on the development Mac. The real KataGo opening-move test also passed. Formatting, strict workspace Clippy, the library build without desktop features, and the routine tests passed. The rebuilt release app passed strict code-signature verification.

### Recorded tabletop strikes

The placement effect uses the first three hits from a recording of a Yunzi stone on a wooden-legged tabletop board. Each excerpt retains the recorded attack, with a short fade on the room sound and matched impact levels. [Original recording by billhails2](https://freesound.org/people/billhails2/sounds/588317/) · [CC0 dedication](https://creativecommons.org/publicdomain/zero/1.0/)

A desktop test places 18 legal stones in each of two seeded sessions and captures the WAVs handed to playback. Every group of three contains all three takes, consecutive strikes differ, and the order varies both within and between sessions. It also measures attack level, the balance between hard contact and low resonance, and energy remaining after 30 ms. The former synthesized sound failed with a contact-to-low-band energy ratio of 0.14. Initially, four moves produced only one distinct sound. Fixed rotation then failed because every group had the same order.

Restoring the synthesized knock for the second move failed the contact check. Freezing playback on the first take failed the rotation check. Reusing an idle AppKit voice loaded with a different recording failed the native playback check. All three mutations were restored.

The shuffle test also caught two temporary changes to the draw order. Keeping the same order after the first group made every group identical. Shuffling the full set without excluding the preceding strike allowed a back-to-back repeat. Both changes were restored.

Formatting, strict workspace Clippy, and the workspace test suite passed with the shuffle enabled. The separate AppKit playback check passed on macOS. All three recordings were present in the rebuilt app and its code signature verified.

## Review chart scales

At 1200×860 the original points axis showed only zero for leads from −5 to +5. The review UI test now reads the painted labels for three ranges, including fractional ticks and a game spanning −36 to +78 points. It checks for an intermediate value on each side of zero, verifies each label against the curve, and checks that the labels fit without overlap. Restoring the default grid reproduced the zero-only scale. Rounding the fractional ticks misplaced a label.

The winrate chart shows the difference between the players’ win probabilities. The UI test plots five positions from certain Black win to certain White win and checks the numeric labels against the curve. Equal chances align with zero at the midpoint. A 75% chance for either player aligns with 50 on that player’s half of the chart. The heading carries the percentage unit and two stones labeled **Black up** and **White down**. Restoring the raw Black percentage failed the label alignment check. Re-enabling vertical axis zoom let a drag move even odds off center and failed the pointer test.

At the minimum sidebar width, moving the player names off the axis reduced the label space from 79 to 30 screen points per chart in the synthetic variation. The color key fits on the heading row. Both plots share the measured score-axis width when longer score labels appear. Restoring the wide gutter or the repeated player names, swapping the stone colors, and ignoring the width of three-digit scores each failed a UI check.

Run the scale and layout checks with `cargo test --test ui -- review_score_axis review_winrate_axis review_charts_use_a_compact`. To render the synthetic variation on a Mac with a working wgpu adapter, run `KATASTRO_CHART_PREVIEW=/tmp/review-chart-axes.png cargo test --test ui variation_charts_dim`.

## Pandanet game-list recovery

On December 9, 2026, an authenticated check with the original importer read the first two archive pages and then read page one again in a new sync. The reported failure had already cleared. The original response was unavailable, so its cause remains unknown.

The service tests reproduce the old error with valid SGF rows under translated headings and with an interrupted session on page two. They exercise the same sync command as the desktop, read the downloaded original, and verify that recovery fetches only the affected page. One fixture keeps returning a landing page while the client sends a stale cookie. Another accepts a fresh login when the archive key expires on page two. A genuine empty list completes sync. An unreadable page containing a record link leaves sync pending.

Six integration tests failed before the fix. The fixtures also cover an explicit sign-in page, English and Japanese maintenance notices, and a maintenance message present only in a script. A persistent failure reports the page number and SGF-link count. The next scheduled check recovers when the fixture resumes serving records. Run these checks with `cargo test --test pandanet --test pandanet_background --test archive_transport --test pandanet_ui`.

Nine temporary changes each failed an integration test. The tests caught requiring a known header on a populated page, rejecting a recognized Japanese empty list, accepting an empty list with an unread record, reusing stale cookies, skipping recovery after an expired key, skipping the retry on an unknown page, hiding the SGF-link count, missing a maintenance notice, and treating script text as a notice. All 20 Pandanet service tests passed again after restoration.

## Disposable analysis cache with chained keys

The analysis cache now uses 128-bit xxh3 keys, one table for complete results and quick library scores, and a version that replaces older caches instead of migrating them. Three tests failed before the change: an unreadable row lost a whole game's chart and blocked its own replacement, a failed open showed the previous game's evaluations beside the new position, and playing a variation after a mid-game setup edit stopped analysis with an error. New checks cover replacing an older cache without touching saved variations, and keys that stay reproducible while following the contents of the model and engine files.

Tests for the retired formats were removed with them: SHA-256 keys, results stored only under a training budget, and roots without candidate moves. The routine suite passes with 271 tests.

A new training test offers the opponent an immediate ko recapture as its most likely move and expects another move. It passed with the old per-candidate replay and fails when candidates are tested without the game's history.

Dropping a copy of a real 568 MB cache with 162,439 results took 1.9 seconds once, and later opens took about a millisecond. Four connections opening it together all succeeded, in 2.0 seconds. That is close to the 3-second lock limit, so opening the cache now waits up to 60 seconds. With another connection holding the lock for 5 seconds, the previous code failed after 3.2 seconds with "database is locked" and the new code opened after 5.1 seconds. This was a manual check, because a routine test would need the same delay.

### Deliberate regressions

Seventeen temporary changes to the cache, scheduling and discovery code ran against the full suite. Twelve failed a test at once. Five survived and led to better tests, which now catch them:

- An impossible cached winrate was accepted, because the damaged fixture lacked other fields too.
- Comment-only nodes were searched as new positions.
- Losses around two moves in a row by one player became exercises. This was two changes, one for each player.
- An interrupted refresh left the old exercise list marked as finished.

Giving archive failures types showed that two sync decisions had no test: stopping after HTTP 429 or 503, and not resubmitting a rejected password on schedule. Both do now.

One change still survives. Removing the scheduler's explicit wait for the first coverage request fails no test, because positions without a score already hold back other work.

All six real-engine checks passed on KataGo 1.19.0 after the last change, and no temporary engine configuration files were left behind.

## Resting while the user is away

Review and library analysis stop after the app has been without focus for a chosen time, 10 minutes by default, and continue when the user returns. The worker tests send the time the user left, so they need no sleeps. They cover staying active one minute before the limit, ending the engine's searches at the limit, keeping the chart, continuing on the same engine, leaving an explicit pause alone, holding library work that a sync adds, analyzing a game opened from another app, turning the setting off, and keeping an error on screen. A desktop test changes only the window's focus state and follows the worker. The settings test types a new time, turns the pause off, reopens the app, and restores the defaults.

Six tests failed before the change: three in the worker, one on the desktop, and two for the setting. The tests for a dropped game and for turning the setting off already passed, since nothing rested yet. The error test was added afterwards. Sixteen temporary changes each failed at least one test, including those three.

The new rows first pushed **Save engine settings** below the pane's visible area. The existing file-dialog test caught it, and the pane now opens tall enough. The full suite passes with 282 tests.

A manual check drove the worker with real KataGo 1.19.0 (Metal) on a synthetic 61-position 19×19 game. GPU use was 92–93% while analyzing and 0–4% while resting, when the engine process used no measurable CPU in 5 seconds. The worker stopped 44 ms after being told of a 10-minute absence. After the return the same process was searching again within 44 ms, with all 61 evaluations kept. Losing and regaining focus in the packaged app's real window has not been checked for a full rest.
