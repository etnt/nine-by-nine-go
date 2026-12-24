# Nine by Nine

Open `index.html` in a modern browser to play 9×9 or 13×13 Go. The file contains the HTML, CSS, JavaScript, audio, and compiled Wasm. Wasm means WebAssembly, a browser format for compiled code. The game needs no server, install, model download, or network connection.

## Play

- You play Black by default. Choose White to let the computer open.
- Choose 9×9 or 13×13 at the top. Changing size starts a new game.
- Easy, Medium, and Hard use 600, 1800, and 4500 search simulations.
- Click an intersection or use the arrow keys and Enter or Space.
- P passes. U undoes your last turn. N starts a new game.
- H shows or hides up to three practice hints.
- T toggles Tactical Vision for groups with one or two liberties.
- M toggles sound. The ? key opens the rules.

Hints show engine estimates and visit counts. They do not change the game. Worker mode uses 1800 simulations. Main-thread mode caps the hint search at 600 simulations. Tactical Vision uses numbered badges and outlines. It does not run a search.

The optional move-review coach analyzes before your turn and runs a follow-up search after your move in normal games. It requires worker mode and pauses during scenarios. A review appears after a drop of at least 10 percentage points. Finished games use the exact final result. You can read the estimates, dismiss the review, or undo and show the engine choice. The Practice panel keeps the latest outcome visible, including when no review meets the threshold. The threshold comes from a small calibration sample and needs more player data.

The Territory button runs 200 seeded simulated games from the current position. It shades each point by estimated Black or White ownership. Shared regions stay neutral. The heatmap is an estimate, not dead-stone detection or a final score. The engine does not change. You can hide or cancel the estimate. The estimate summary appears in the game status area.

After a normal game ends, the Analyze game button runs a post-game review in worker mode. It analyzes each of your moves and ranks the largest estimated drops. It still lists the largest drops when no single move reaches the 10-point threshold. Click a move to see the position before it with B for the engine choice and P for your move. Use Previous, Next, or Try from here to inspect or replay a position. The review shows progress and can be cancelled. Its win rates are estimates, not certain results.

The Practice panel also loads twelve 9×9 capture and life-and-death scenarios. They cover center groups, corner groups, side groups, and several eye-forming shapes. Load starts a preset. Retry restores its setup. Exit returns to a normal game. Scenario goals and results appear in the panel.

Try it [here](https://etnt.github.io/nine-by-nine-go)

Two passes end the game. Chinese area scoring counts stones and surrounded empty points. White receives 6.5 komi, which means extra points.

The engine enforces captures, suicide prevention, simple ko, and positional superko. Positional superko bans a move that repeats any earlier board position. Dead stones are not marked or removed automatically. Capture them before passing.

Search runs in a Web Worker, which is a background browser task. If the browser blocks Blob workers, a smaller search runs on the main thread.

## Make targets

Run `make` to build the game and run all checks. Use `make fmt` to format the Rust code, `make build` to rebuild `index.html`, `make test` to build and test, and `make clean` to remove build output.

## Rebuild

Install Rust, Cargo, Python 3, and the Wasm target. Then run these commands in the project directory.

```sh
rustup target add wasm32-unknown-unknown
python3 build.py
```

The build compiles `engine/` in release mode. It encodes `go9x9.wasm` as base64 text. It also inlines `src/practice.js` and `src/scenarios.json`. It replaces the placeholders in `src/template.html` and writes `index.html`.

## Test

Run these commands in the project directory.

```sh
cargo test --manifest-path engine/Cargo.toml
python3 build.py
node tests/wasm_smoke.mjs
node tests/practice_state.mjs
node tests/scenarios_smoke.mjs
node tests/coach_smoke.mjs
```

The Rust suite covers captures, suicide, ko, superko, scoring, and deterministic search. It also covers PUCT, RAVE, practice analysis, liberty reports, and complete AI self-play. The Node smoke test reads the Wasm from the final HTML. It checks the C ABI, non-mutating analysis, and a complete AI-vs-AI game. The practice-state test covers request tokens, candidate ranking, visit thresholds, estimate formatting, post-game mistake ranking, and scenario goals. The scenario smoke test checks every setup and complete solution or failure path against the final Wasm.

## Publish to GitHub Pages

The workflow in `.github/workflows/pages.yml` builds and tests the game. It deploys the site after each push to `main`.

1. Open the repository Settings on GitHub.
2. Select Pages.
3. Set Source to GitHub Actions under Build and deployment.
4. Push to `main` or start the workflow manually from Actions.

The workflow publishes the generated `index.html`. The site URL appears in the workflow summary and the Pages settings.

## Implementation

The rules use dependency-free Rust. Flood fill calculates liberties and captures. Deterministic Zobrist hashes track earlier board positions.

The opponent uses Monte Carlo Tree Search (MCTS). MCTS evaluates possible futures with simulated playouts. PUCT balances new moves and moves with known value. RAVE means Rapid Action Value Estimation. It shares value between related moves.

Capture, atari, self-atari, locality, and 3x3 pattern heuristics guide the search. Atari means that a group has one liberty left. These heuristics keep the Wasm binary small. No external neural-network weights are used. Tree expansion enforces root and ancestor superko. Fast playouts use simple ko as an approximation.

The browser uses a plain C ABI, which is the exported function interface. This approach needs no Wasm-bindgen glue. The UI reads the 81-cell board from exported linear memory. A Blob Web Worker keeps search off the UI thread.

The interface includes responsive wood and stone rendering. It also includes keyboard controls, reduced-motion support, synthesized Web Audio effects, and an optional territory heatmap.

## Files

- `index.html` is the finished game. Open or share this file.
- `src/template.html` contains the editable UI source and build placeholders.
- `src/practice.js` contains pure practice-state helpers.
- `src/scenarios.json` contains validated 9×9 practice positions and goals.
- `engine/src/` contains the Rust rules and MCTS engine.
- `tests/scenarios_smoke.mjs` tests the scenario presets.
- `tests/coach_smoke.mjs` checks coach calibration against real search reports.
- `build.py` builds the single-file game.
- `tests/wasm_smoke.mjs` tests the final artifact.
- `.github/workflows/pages.yml` builds, tests, and publishes the site.
