# Katastro

Native macOS Go review app in Rust, powered by KataGo.

- Cached points and winrate charts that refine in the background.
- Autosaved variations in a tree that preserves the original game.
- AI move suggestions and optional group strength overlays.
- Automatic OGS, Fox, and Pandanet downloads and a searchable local game library.
- Play as Black or White against a human-like opponent from 20 kyu to 9 dan.
- Training from costly mistakes in your games, with a 1-dan opponent and blind retries.

## Run

For Apple Silicon Macs running macOS 13 or later, download the Katastro app ZIP from the latest GitHub release, unzip it, and move **Katastro.app** to Applications. The app includes KataGo and its models.

On an Apple Silicon Mac running macOS 13 or later, install Rust 1.95 or newer and the Xcode command-line tools. The first desktop build downloads a SHA-256-pinned runtime (~192 MiB) containing KataGo 1.18.2, a review model, and the HumanSL model. KataGo runs locally using Metal.

```sh
cargo run --release
# Or open a game directly
cargo run --release -- game.sgf
```

To create a movable, ad-hoc-signed app with everything needed for offline review, training, and play, run

```sh
bash scripts/package-macos.sh
open local/Katastro.app
```

An offline rebuild can use the populated Cargo and runtime caches with `KATASTRO_OFFLINE=1 cargo build --locked --offline`. The runtime archive lives in `~/Library/Caches/Katastro/build-runtime`. Set `KATASTRO_RUNTIME_CACHE` to use a different directory. The engine and models are GitHub Release assets. Their pinned source recipe and checksums live in `runtime/`. The repository contains no submodules or engine/model binaries.

**Engine** lets you override the bundled executable or review model and adjust search effort and parallelism. Analysis pauses after another app has been in front for 10 minutes and continues when you return; change the time or turn it off there. [Engine settings](docs/engine-settings.md)

## Play against AI

Choose **Play AI**, select an opponent rank, your color and a 9×9, 13×13 or 19×19 board, then choose **Start game**. The default is 5 kyu on 19×19 with you playing Black. Each rank selects KataGo’s modern HumanSL profile and samples its predicted human moves. The ranks approximate playing style and difficulty and can differ from server ratings. [KataGo’s HumanSL analysis guide](https://github.com/lightvector/KataGo/blob/v1.18.2/docs/Analysis_Engine.md#human-sl-analysis-guide) · [Upstream 5-kyu configuration](https://github.com/lightvector/KataGo/blob/v1.18.2/cpp/configs/gtp_human5k_example.cfg)

Games use Chinese area scoring with 7.5 komi. Capture disputed or dead stones before passing. Two consecutive passes count the position on the board. Resignation also records a result. Every move is saved in a local SGF. Choose **Review game** at the end to analyze it and explore variations.

## Controls

Click the board to explore a variation. The tree keeps the played game on top and shows each move’s board coordinate below its numbered stone. Click a stone or its coordinate to revisit the position. A gold line traces the selected variation back to its fork. You can also navigate by clicking a chart.

Stone placements shuffle three recorded strikes of a Yunzi stone on a wooden tabletop board. Each plays once per shuffle, and consecutive moves always sound different. **Mute stones** silences them across review, training, and games against the AI. Katastro remembers the setting when you reopen the app. [CC0 recording by billhails2](https://freesound.org/people/billhails2/sounds/588317/)

The chevrons beside the move number in **Variations** step backward and forward. Open **⋯** to jump to the first position or the last played move, or to play a pass from the current position.

| Input | Action |
| --- | --- |
| Left / Right | Previous / next move |
| Up / Down | Switch variation rows |
| Home / End | Root / last original move |
| P | Pass |
| Space | Analyze / pause |
| Cmd+O / Cmd+S | Open / export SGF |

## Game libraries

For Online Go Server, open **Games → Sync settings → OGS sync**, enter your OGS username, and choose **Connect and sync**. Katastro downloads your finished public games. Select **OGS games** to review them or choose **Train on OGS** to practice as that player.

For Fox, open **Games → Sync settings → Fox sync** and enter your Fox username. The filters in **Games** let you browse one server or all of them together. [Fox sync](docs/fox-sync.md)

For Pandanet, open **Games → Sync settings → Pandanet sync**, enter your login, and choose **Connect and sync**. **Remember login in Keychain** enables automatic sign-in after reopening. With automatic sync enabled, Katastro checks on startup and every 15 minutes while the app is open.

Open **Games → Overview** for your overall win rate and W–L record, comeback and blunder rates, and records by color, weekday, and local time of day. The date range, server, and search apply across the pane. **Compare previous period** adds the preceding record and the change in win rate in percentage points. The **Game list** tab lets you open individual games.

In **Overview**, select **Show rank history** to overlay OGS, Fox, and Pandanet. The graph starts collapsed. Each point uses your rank recorded in a game matching the filters. The legend shows the most recent matching rank on each server. Increase a server’s sync history limit to include older games. Pandanet’s `+` marks the upper half of a rank. [Pandanet’s ranking guide](https://pandanet-igs.com/communities/pandanet/60)

In **Games**, **Blunders** shows losses where your score gained at least the chosen number of points from the opening evaluation. **Comebacks** shows wins where your opponent gained that much. Both thresholds start at 20 points. Open **Thresholds** to set them independently, including fractional points. Changes apply immediately to saved analysis across all servers and both comparison periods, without another KataGo run.

**Date range** starts at **Last 90 days**. Choose **Last 30 days**, **This year**, **All time**, or **Custom…** to set inclusive start and end dates. The table shows game times in your Mac’s time zone and filters on that local date. Records with only a date keep their recorded day. Games without a usable date appear under **All time**. **Compare previous period** shows the preceding window of equal length and the change in percentage points. The app remembers your range, comparison choice, and thresholds.

Katastro first covers synced games at **8 visits per played position** so the overview can show provisional comeback and blunder rates. It takes the newest remaining game from each server in turn. Once the whole library has scores, it refines them to **64 visits** across all games before confirming training opportunities at **512 visits**. Existing compatible scores count toward each pass. **Games → Overview** shows progress and lets you pause or resume background analysis. A manual pause also applies to games arriving during the session.

Comeback rates use classified wins. Blunder rates use classified losses. Both follow your server and search filters. Games uses the connected account, the recorded result, and saved KataGo scores on the played line. A provisional classification can change as stronger scores arrive. Incomplete games stay pending until the available scores establish a category. Draws and games with an unreadable original, unidentified player, or unknown winner appear as unavailable.

Overall, color, weekday, and time-of-day win rates use the recorded result and work before a game has any KataGo analysis. The time table groups games into six-hour blocks. Select **By hour** for individual hours. Times use your Mac’s local clock. Fox supplies the start time, OGS supplies the finish time, and Pandanet supplies its archived game time. Date-only games count toward their weekday and appear under **Unknown time**. Games without a decisive result for the connected player are tallied separately.

Click **Games** in the toolbar to browse downloaded games in a table with date, players, ranks, winner, win condition, and server. Click any heading to sort; click again to reverse. Player columns sort by name, and point margins sort numerically. A small gold trophy marks your wins. The table grows vertically with the library window, including when sync settings are open. Search by player/date/result, resize columns as needed, and click a row to open its review. Right-click a row and choose **Show in Finder** to select its downloaded SGF. Under **Sync settings**, each server’s history defaults to the latest 200 games; choose another limit or all games. Expanding it downloads older records; lowering it keeps existing downloads.

Downloads run two at a time. Existing game IDs with local SGFs are skipped, and failed downloads are retried. Routine checks stop at a fully downloaded archive page; a daily scan checks the selected history range for gaps. Downloaded originals are preserved separately from autosaved review variations.

## Training

Click **Train** to set up a session. From **Games**, select a server and use its training shortcut, such as **Train on OGS**. Exercises reuse the library’s 64-visit pass and compatible deeper review scores. Background work runs when no review is open or while you browse Games over a paused or finished review. Active review analysis, training and Play against AI take priority. Setup uses your latest 20 games by default, with randomized game selection and repeated misses of the same key move grouped into one problem. Play five or ten moves against a 1-dan HumanSL opponent, on positions where one of your moves lost at least 5 points, then compare the attempt with the recorded continuation in an overlaid score graph. Training uses points only. Passing depends on reducing cumulative point losses on your own moves; opponent blunders and later gains do not cancel earlier mistakes.

Retry without hints after a failure, choose **Next problem** after any result or while exploring, or pass/give up to explore suggested lines in the normal reviewer. Training uses the bundled HumanSL model. See the [training policy and test instructions](docs/training.md).

## Storage

- Reviews and completed training attempts: `~/Library/Application Support/Katastro/reviews.sqlite`
- Training review SGFs: `~/Library/Application Support/Katastro/Training/`
- Games against the AI: `~/Library/Application Support/Katastro/Played Games/`
- Each server keeps its originals and sync index in its own folder under `~/Library/Application Support/Katastro/` (`OGS/`, `Fox/`, and `Pandanet/`).
- Remembered Pandanet password: macOS login Keychain
- Analysis cache: `~/Library/Caches/Katastro/analysis.sqlite`

## Docs

[Architecture](docs/design.md) · [Framework research](docs/research.md) · [Testing and validation](docs/validation.md) · [Contribution rules](AGENTS.md)
