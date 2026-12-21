# Nine by Nine

Open `index.html` in a modern browser to play. The file contains the HTML, CSS, JavaScript, audio, and compiled Wasm. Wasm means WebAssembly, a browser format for compiled code. The game needs no server, install, model download, or network connection.

## Play

- You play Black by default. Choose White to let the computer open.
- Easy, Medium, and Hard use 600, 1800, and 4500 search simulations.
- Click an intersection or use the arrow keys and Enter or Space.
- P passes. U undoes your last turn. N starts a new game.
- M toggles sound. The ? key opens the rules.

Try it [here](https://etnt.github.io/nine-by-nine-go)

Two passes end the game. Chinese area scoring counts stones and surrounded empty points. White receives 6.5 komi, which means extra points.

The engine enforces captures, suicide prevention, simple ko, and positional superko. Positional superko bans a move that repeats any earlier board position. Dead stones are not marked or removed automatically. Capture them before passing.

Search runs in a Web Worker, which is a background browser task. If the browser blocks Blob workers, a smaller search runs on the main thread.

## Rebuild

Install Rust, Cargo, Python 3, and the Wasm target. Then run these commands in the project directory.

```sh
rustup target add wasm32-unknown-unknown
python3 build.py
```

The build compiles `engine/` in release mode. It encodes `go9x9.wasm` as base64 text. It replaces the placeholder in `src/template.html` and writes `index.html`.

## Test

Run these commands in the project directory.

```sh
cargo test --manifest-path engine/Cargo.toml
python3 build.py
node tests/wasm_smoke.mjs
```

The Rust suite covers captures, suicide, ko, superko, scoring, and deterministic search. It also covers PUCT, RAVE, and complete AI self-play. The Node smoke test reads the Wasm from the final HTML. It checks the C ABI and plays a complete AI-vs-AI game.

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

The interface includes responsive wood and stone rendering. It also includes keyboard controls, reduced-motion support, and synthesized Web Audio effects.

## Files

- `index.html` is the finished game. Open or share this file.
- `src/template.html` contains the editable UI source and Wasm placeholder.
- `engine/src/` contains the Rust rules and MCTS engine.
- `build.py` builds the single-file game.
- `tests/wasm_smoke.mjs` tests the final artifact.
- `.github/workflows/pages.yml` builds, tests, and publishes the site.
