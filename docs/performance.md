# Analysis scheduling benchmark

`tests/utilization.rs` measures completed work and selection latency through the public review worker with real KataGo. It requires an installed engine, a compatible model, and a private directory containing at least two legal 19×19 SGFs with 150–350 main-line positions. It selects two games deterministically by length and content hash and uses their first 96 moves. Originals are read only. Temporary SGFs, review databases and analysis caches are removed after each run; results contain hashes and timings, not game content or player names.

The workload first warms a persistent engine on a separate synthetic game, then opens an uncached real-game prefix. It measures complete initial chart coverage and all 97 positions reaching 64 visits. It pauses and checks that completed results were persisted. Next it creates 24 legal independent variations in middle-game positions, warms another engine, opens the saved review, and makes eight selections while background analysis continues. It records the first estimate and 64-visit result for each selected position, and elapsed time until all 24 variations reach 64 visits, again checking the cache. Selection timings end at worker snapshots; they exclude GUI frame presentation. Visits measure effort, not evaluation accuracy.

```sh
KATASTRO_TEST_ENGINE=/absolute/path/to/katago \
KATASTRO_TEST_MODEL=/absolute/path/to/model.bin.gz \
KATASTRO_SGF_DIR=/absolute/path/to/private/sgfs \
KATASTRO_UTIL_RECORD=local/utilization.json \
cargo test --release --test utilization -- --ignored --nocapture
```

The default is three trials on each of two games. Set `KATASTRO_UTIL_TRIAL=0` and `KATASTRO_UTIL_SAMPLE=0` to run one case. The output records the engine/model/configuration profile, source hashes, position count and individual timings. Keep outputs in ignored `local/`.

For before/after comparisons, copy the same harness into a detached baseline worktree and build optimized binaries ahead of measurement. **Use separate Cargo target directories for the two worktrees**: sharing a target directory can reuse stale artifacts when switching checkouts. Verify that the binaries differ, while the engine/model/configuration profiles and source hashes match. Alternate execution order across cases. Run only one engine workload at a time, with no compilation or other benchmark in parallel. Report elapsed times and their variability rather than inferring throughput from request counts. Machine load, thermals, model, board size and engine backend affect results.

On macOS, `ioreg -r -c AGXAccelerator -a` can expose `PerformanceStatistics` → `Device Utilization %`. This is a coarse system-wide counter, including other applications and window rendering; it is supplementary evidence, not proof that Katastro saturates the GPU. A busier device is useful only when completed analysis and interaction behavior also improve.

Real-engine protocol and cache regression checks are separate from this workload:

```sh
KATASTRO_TEST_ENGINE=/absolute/path/to/katago \
KATASTRO_TEST_MODEL=/absolute/path/to/model.bin.gz \
cargo test --test engine -- --ignored --nocapture --test-threads=1

KATASTRO_TEST_ENGINE=/absolute/path/to/katago \
KATASTRO_TEST_MODEL=/absolute/path/to/model.bin.gz \
cargo test --test fox live_fox_analysis_and_cache -- --ignored --nocapture
```

## Time to first library statistics

The following check times a complete 8-visit preview and the original 64-visit screening workload on the same 19×19 main line. Each pass uses a fresh real engine and empty temporary databases. Timing starts before engine launch and ends when the last position is saved. The check reopens the cache and verifies the score depth of every position. Use a played SGF with a supported main line and run the check while other engine work is idle.

On an Apple M3, the same 197-position game took **23.21 seconds at 8 visits** and **143.47 seconds at 64 visits**. This was one run per budget with Metal KataGo 1.18.2, the b10c384 model, eight parallel positions, and one thread per position. These timings cover the background screening path and SQLite writes. A library with compatible scores can skip searches, and the Games window refreshes its statistics separately.

```sh
KATASTRO_TEST_ENGINE=/absolute/path/to/katago \
KATASTRO_TEST_MODEL=/absolute/path/to/model.bin.gz \
KATASTRO_TEST_SGF=/absolute/path/to/game.sgf \
cargo test --release --test performance library_statistics_coverage_latency -- --ignored --nocapture
```

## Resuming a fully cached review

The release benchmark seeds a temporary cache with 64-visit evaluations and ownership for every node of one SGF. With the review capped at 64 visits, it measures the time from each Analyze command to the worker’s running snapshot after a pause. Each of seven resumes checks that the complete chart is available. The engine process and file-system cache are warm. No search or frame presentation is timed.

```sh
KATASTRO_TEST_ENGINE=/absolute/path/to/katago \
KATASTRO_TEST_MODEL=/absolute/path/to/model.bin.gz \
KATASTRO_TEST_SGF=/absolute/path/to/game.sgf \
cargo test --release --test performance warm_resume_to_worker_snapshot -- --ignored --nocapture
```

On Apple Silicon, replacing software SHA-256 with the accelerated implementation already used by the TLS stack reduced the following median times. Both builds hashed the complete model and executable on every resume. Each pair used the same local SGF and assets, with execution order alternated across games.

| Main-line positions | Previous median | Updated median |
| ---: | ---: | ---: |
| 199 | 112.88 ms | 24.52 ms |
| 217 | 113.41 ms | 25.23 ms |
| 229 | 113.17 ms | 25.67 ms |

## Repeated work over a cached library

Position keys used to hash the complete move history of every position, so the cost of a game grew with the square of its length. Chained keys identify every position in one walk, and library scores are read from a column instead of from stored JSON. The benchmark fills a temporary cache with 64-visit scores for 100 local games (19,487 positions) and reports medians of five passes, per game. The stored results are minimal, so reopening real reviews also pays for decoding candidates and ownership.

| Work per game | Before | After (two runs) |
| --- | ---: | ---: |
| Games statistics | 2.63 ms | 0.59, 0.64 ms |
| Reading a review's cached chart | 2.32 ms | 0.33, 0.36 ms |
| Planning the first engine request | 3.50 ms | 0.09, 0.09 ms |
| Background library pass | 25.03 ms | 2.93, 3.09 ms |

```sh
KATASTRO_SGF_DIR=/absolute/path/to/games \
cargo test --release --test import_performance cached_library -- --ignored --nocapture
```

## Sampling an opponent's move

Choosing a human-like reply copied and replayed the whole game for each legal candidate. It now replays the game once and tests every candidate against that board and ko history. For a synthetic 200-move 19×19 game with 362 weighted moves, the median of 21 release-build samples fell from 22.08 ms to 0.10 ms.

## Resuming with fast file hashes

Resuming a review hashes the complete model and engine files and identifies every cached position. The `warm_resume_to_worker_snapshot` check above, run alternately on the previous and current code with the same 199-position game, b10c384 model and KataGo 1.19.0, gave medians of 26.17 and 27.39 ms before and 6.58 and 7.14 ms after. The difference combines xxh3 file hashes with chained position keys.
