# Practice Mode Implementation Plan

Status: Proposed

Source: `PRACTICE-MODE-IDEAS.md`

## Goal

Add opt-in tools that help beginners read the board, find candidate moves, and repeat tactical positions.

Keep the normal game unchanged by default. Practice tools must not start extra searches until the player asks for them or enables the coach.

Keep the game offline and self-contained. Do not add a runtime service, a neural network, or a network dependency.

## Terms

- Wasm means WebAssembly, a browser format for compiled code.
- The C ABI is the exported function interface between JavaScript and Wasm.
- A playout is a simulated game.
- Backpropagation copies playout results up the search tree.
- Monte Carlo Tree Search (MCTS) evaluates possible futures with playouts.
- The root is the current position in the search tree.
- A root child is the position after one candidate move.
- A visit counts one simulation that passes through a node.
- A liberty is an empty point next to a group.
- Ko restricts immediate recapture.
- Positional superko bans every earlier board position.
- UI means user interface.

## Current code and constraints

- `src/template.html` contains the editable HTML, CSS, and JavaScript.
- `build.py` embeds the Rust Wasm binary in `src/template.html` and writes `index.html`.
- The Pages workflow copies the generated `index.html` to `_site/index.html`. Do not hand-edit either generated file during implementation.
- `engine/src/lib.rs` exposes a plain C ABI. The current interface can reset, play, generate a move, and read the board.
- `go_genmove` runs a search and applies the selected move. Practice analysis needs a separate call that leaves the game unchanged.
- `engine/src/mcts.rs` already has `search_stats` and `RootChildStat`. The C ABI does not expose this data.
- The current backpropagation skips the root node's value. Root-child values exist, but a root position win rate does not.
- `Board::group_libs` already calculates liberties. No per-point liberty data reaches the UI.
- The UI stores played moves in `state.moves`. `rebuild` restores a position by resetting the engine and replaying those moves.
- `state.gen` rejects stale async results. A practice request needs the same protection.
- The worker runs one synchronous engine call at a time. A timeout does not stop the active Rust search.
- The main-thread fallback caps normal searches at 600 simulations. Automatic practice searches must stay disabled in this mode. Explicit searches need a cap.
- `turnOfLength` assumes an empty board with Black to move. Custom scenarios need explicit initial-turn state.
- MCTS uses heuristic playouts and simple ko inside those playouts. Its win rates are estimates, not proven results.

## Product decisions

1. Add a Practice panel to the existing sidebar. Keep normal play as the default.
2. Make Hint an on-demand action. Do not run continuous background analysis for hints.
3. Make Tactical Vision a toggle. Liberty calculation does not need MCTS.
4. Define scenarios as validated setup-move sequences. Use compact board strings as test expectations, not as the initial runtime loader.
5. Describe all search output as an engine estimate. Do not present it as certain knowledge.
6. Defer the territory heatmap until the core practice tools work and their cost is measured.

## Delivery order

| Phase | Deliverable | Release status |
| --- | --- | --- |
| 0 | Non-mutating analysis interface and request lifecycle | Required foundation |
| 1 | Top-three Hint overlay | First release |
| 2 | Tactical Vision liberty overlay | First release |
| 3 | Scenario player with retry and undo | First release |
| 4 | Move-review coach with best-move undo | After evaluation calibration |
| 5 | Territory estimate heatmap | Later option |

This order keeps the hint-first priority from the ideas document. It moves deterministic liberty help ahead of blunder alerts. It also adds scenario support before the coach because the coach must restore exact positions.

## Phase 0: Analysis foundation

### Engine work

1. Add a search report in `engine/src/mcts.rs`. Include the root player, root visits, root value sum, position hash, move number, simulations, and all expanded root children.
2. Backpropagate the root value from the root player's perspective. Keep the existing child-value meaning unchanged.
3. Keep `search` and `go_genmove` behavior compatible. Analysis must not call `Game::play` or change the board, turn, history, captures, or pass count.
4. Sort root children by visits, then value, then move index. Use a stable order for ties.
5. Convert a value sum to a win-rate estimate with `winRate = (valueSum / visits + 1) / 2`. Return no estimate when visits equal zero.
6. Add a non-mutating `go_analyze(simulations, seed)` call in `engine/src/lib.rs`.
7. Expose the latest report through scalar C ABI getters. Follow the existing pointer and scalar style. Include getters for the position key, root estimate, child count, move, visits, and child estimate.
8. Basis points are hundredths of a percent. Store estimates as integers from 0 to 10000 at the C ABI boundary. Use `-1` for unavailable data.
9. Include pass as move 81 in the report. Let the UI decide how to display it.
10. Bump `go_version()` for the ABI addition. Keep the Rust package version and the reported engine version aligned.

For root children, the player who made the child move is the root player. The existing child value therefore already uses the correct perspective for a root candidate estimate.

### Browser work

1. Add `analyze` to `engineOpsFactory` in `src/template.html`.
2. Add the same method to the worker dispatch and `_callLocal`. Keep `engineOpsFactory` self-contained because the build serializes it into the worker.
3. Add a practice state object for the active report, pending request, visible overlays, and enabled tools.
4. Capture `state.gen`, the move number, the turn, and the position hash with each request. Ignore a reply when any value no longer matches.
5. Prevent duplicate analysis requests for the same position and budget.
6. Treat New game, Undo, scenario changes, and Cancel as cancellation points. Increment `state.gen` before rebuilding.
7. Use `hardReset` and `rebuild` to cancel an active worker search. A timeout alone does not cancel Rust code.
8. Keep the existing main-thread search guard. Cap explicit analysis at `MAIN_FALLBACK_SIMS` in the first version. Do not run automatic coach or territory searches on the main thread.
9. Clear reports and overlays after a move, undo, reset, scenario change, or engine restart.
10. Put report ranking and position-key helpers in `src/practice.js`. Inline this file at build time. Keep the helpers pure for Node tests.

### Tests and exit criteria

- The same state, simulation count, and seed produce the same report.
- Analysis leaves every public game-state getter unchanged.
- Root and child estimates stay within 0 to 10000 when data exists.
- Near-terminal positions with known results test the Black and White value perspectives.
- Root candidates obey positional superko.
- Pass and zero-visit children have defined behavior.
- Late replies cannot update a newer position.
- Worker cancellation restores the exact move history.
- All existing Rust and Wasm smoke tests pass without changing normal computer move selection.
- A fixed-seed regression test protects the normal `go_genmove` result during the refactor.

## Phase 1: Top-three Hint overlay

### User experience

1. Add a Hint button with keyboard shortcut H.
2. Run a 1800-simulation search only after an explicit request on the human turn.
3. Rank root children by visits, then value, then move index.
4. Apply a tested minimum-visit rule before showing an estimate. Show fewer than three candidates when data is limited.
5. Place ranked markers on the board. Use rank numbers and text, not color alone.
6. Show an adjacent text list with coordinate, rank, rounded win-rate estimate, and visit count.
7. Show Pass in the text list only. Do not try to place a board marker for move 81.
8. Label the values as engine estimates. Avoid implying that the percentages are exact.
9. Let H hide a visible hint. Clear the hint after any board change.
10. Do not play the suggested move or change `state.moves` when a hint appears.

Use a text list beside the board instead of putting percentages inside small circles. This keeps the board readable on small screens and gives screen readers access to the same data.

### Implementation work

- Add the Practice panel, Hint button, overlay container, and hint list to `src/template.html`.
- Add hint CSS that works with the existing stone, ghost, cursor, and last-move layers.
- Cache reports by position key and simulation budget so Hint and the later coach can share a result.
- Extend `render` to draw only hints that match the current snapshot.
- Extend `cacheRefs`, `bindUI`, the keyboard handler, and the rules dialog.
- Announce the best candidate through the existing polite live region. Do not announce every search update.

### Tests and exit criteria

- Hint returns legal moves for the current full game history.
- The board and engine move number stay unchanged after a hint.
- Hint is unavailable during the computer turn, while busy, and after game over.
- A stale hint never appears after undo, reset, or scenario loading.
- Pass appears only in the text list.
- Keyboard and screen-reader users receive the candidate coordinates and estimates.
- The 600-simulation main-thread fallback remains usable.
- Normal games start without a practice search.

## Phase 2: Tactical Vision liberty overlay

### Engine work

1. Add a per-point liberty report in `engine/src/board.rs`.
2. Use one flood fill per group. Count each shared liberty once.
3. Assign the group result to every stone in that group.
4. Use a compact 81-byte format: 0 for empty, 1 for one liberty, 2 for two liberties, and 3 for three or more liberties.
5. Expose the report through a stable `go_liberties_ptr()` C ABI pointer.
6. Recompute the report after state-changing calls or on demand. Keep analysis non-mutating.

### User experience

1. Add a Tactical Vision button with keyboard shortcut T and `aria-pressed` state.
2. Outline stones in groups with one or two liberties.
3. Use different text or shapes for one liberty and two liberties.
4. Add the liberty count to each affected point's accessible label.
5. Update the overlay after moves, captures, undo, and scenario loading.
6. Remove every highlight when the toggle turns off.
7. Use static highlights by default. Do not depend on pulsing animation.

### Tests and exit criteria

- Corner, edge, and center groups return the correct capped counts.
- Connected stones share one group result.
- Shared liberties are counted once.
- Captures update the report.
- Both colors use the same rules.
- Empty points use the defined sentinel.
- The overlay matches the engine report after undo and scenario retry.
- The feature works in worker and main-thread modes without running MCTS.

## Phase 3: Scenario player

### Scenario format

Add `src/scenarios.json`. Teach `build.py` to inline it into the generated HTML so the published game remains one file.

Give each scenario these fields:

- `id`, `title`, and `instructions`
- `setupMoves`, which is a legal move sequence from the empty board
- `humanColor` and `simulations`
- explicit success and failure rules
- an 81-character `expectedBoard` for tests
- expected turn, captures, passes, and move number for tests

Encode `expectedBoard` as 81 row-major characters. Row-major order reads left to right, then top to bottom. Use `.` for empty, `b` for Black, and `w` for White.

Derive the initial turn from `setupMoves`. Do not trust a separate turn field at runtime. End each initial setup with the human player to move. Add computer-opening scenarios only with a fixed seed and explicit history handling.

Start with three to five validated scenarios. Expand to 10 to 15 before the full scenario release. Include capture, escape, ko, and endgame positions.

Do not add a raw `load_board(ptr, turn)` call in this phase. A board and turn do not preserve the full game state. This state includes ko, captures, passes, move number, and positional superko history. Add a raw loader only with a complete versioned state format. Also design a way to restore history.

### Game-state work

1. Add `state.scenario` and immutable `state.setupMoves`.
2. Keep `state.moves` limited to moves played after the scenario setup.
3. Change `rebuild` to replay `setupMoves` followed by `state.moves`.
4. Replace the empty-board assumption in `turnOfLength` with the derived scenario turn.
5. Make Retry restore only the setup position.
6. Make Exit scenario restore a normal new game.
7. Clear hints, coach messages, and territory data on Load, Retry, Undo, and Exit.

### Goal and UI work

1. Add a scenario picker, Load button, Retry button, Exit button, goal text, and goal status.
2. Show the scenario's color and search budget. Lock those settings while the scenario runs.
3. Evaluate explicit goals against validated snapshots. Start with three goal types. Capture target stones. Keep a target group alive for a fixed number of turns. Win after two passes.
4. Give each scenario explicit success and failure conditions. Do not infer life and death from an MCTS win rate.
5. Show a practice result banner instead of treating every scenario ending as a normal game result.
6. Validate each position with the intended search budget. Do not assume that 4500 simulations solves a life-and-death problem.

### Tests and exit criteria

- Every setup sequence is legal under the current rules.
- Every `expectedBoard` and state expectation matches the engine after setup.
- Setup replay preserves ko and superko history.
- Undo works when White has the first scenario turn.
- Retry restores the exact setup position and clears old overlays.
- Solution and failure lines produce the declared goal result.
- Exit restores normal controls and a fresh game.
- Add `tests/scenarios_smoke.mjs` to run these checks against the final embedded Wasm.

## Phase 4: Move-review coach

### Evaluation method

Use candidates from one pre-move report for the first coach version.

1. When the coach is enabled, analyze the current human position with a fixed budget.
2. After the human move, find that move in the same root report.
3. Compare the chosen child's estimate with the engine-selected child's estimate from that same report. The engine selects by visits, then value.
4. Require a minimum visit count for both children. Show no alert when the data is insufficient.
5. Start with a 15-percentage-point review threshold. Calibrate it with recorded beginner positions before release.
6. Reuse a Hint report when its position and budget match.

This method avoids a misleading comparison across the computer reply. Comparing the position before the human move with the position after the computer move would measure both moves.

Do not label every threshold crossing as a proven blunder. Use copy such as "The engine prefers another move" and show both estimates with their visit counts.

### User experience

1. Make the coach a separate opt-in setting.
2. Show a non-intrusive review banner after the computer reply.
3. Provide Review move, Undo and show best move, and Dismiss actions.
4. Never undo or play a move automatically.
5. On Undo and show best move, restore the exact pre-move position first. Then render the stored best candidate.
6. Remove the human move and any computer reply during that restore.
7. Handle a chosen Pass and a game-ending move without invalid coordinates.
8. Clear the coach report after undo, reset, or scenario changes.

### Tests and exit criteria

- Synthetic reports test threshold, perspective, pass, and low-visit behavior.
- The chosen move and best move come from the same position and search budget.
- No alert appears when practice mode or the coach is off.
- Best-move undo restores the board, turn, captures, passes, and history.
- A stale report cannot attach to a newer move.
- Recorded positions show that the threshold gives useful feedback without constant alerts.

## Phase 5: Territory estimate heatmap

Keep this phase optional until Phases 0 through 4 meet their release gates.

1. Refactor the playout code to return its final board when ownership collection is enabled.
2. Add a per-point ownership helper that agrees with Chinese area scoring. Count stones, solely bordered empty regions, and neutral regions explicitly.
3. Run a fixed set of seeded playouts from the current position without changing the game.
4. Aggregate Black and White ownership counts for all 81 points. Include the sample count and position key in the report.
5. Start with 200 playouts in the worker. Measure speed before choosing a final budget.
6. Render the heatmap only after an explicit request. Do not update it continuously.
7. Add a legend, a text alternative, and a clear button. Label the shading as an estimate.
8. Test determinism, count bounds, neutral regions, known territory, and agreement with final scoring.

The current playouts use simple ko and a move limit. Document that limit beside the feature. Do not present the heatmap as dead-stone detection or a final score.

## Cross-cutting requirements

### Accessibility

- Add H and T to the rules dialog and keyboard handler.
- Ignore game shortcuts while a dialog, editor, or form control has focus.
- Use `aria-pressed` for toggles and the existing live region for important results.
- Pair every color with text, a number, or a shape.
- Preserve focus when banners and overlays open or close.
- Test reduced motion, keyboard-only play, and narrow screens.

### Performance

- Record Wasm size and search time before each phase.
- Keep normal games free of practice-search costs.
- Use explicit requests for expensive reports.
- Test worker and main-thread modes on a low-powered device.
- Set a binary-size and response-time budget from the recorded baseline.

### Test structure

- `tests/practice_state.mjs` tests report ranking, position keys, and coach thresholds. These tests call the pure helpers in `src/practice.js`.
- `tests/wasm_smoke.mjs` tests the exported engine calls in the final HTML.
- `tests/scenarios_smoke.mjs` tests every scenario against the final Wasm binary.
- The browser checklist covers page rendering, focus, keyboard input, and responsive layout.

### Documentation and generated files

- Update `README.md` with controls, scenario rules, estimate limits, and test commands.
- Edit source files, scenario data, tests, and documentation. Do not hand-edit generated HTML.
- Generate `index.html` with `python3 build.py`.
- Update `.github/workflows/pages.yml` to run the new Node tests.
- Let the Pages workflow generate `_site/index.html`.

## Test and release gates

Run these checks after Phase 0 and every later phase:

```sh
cargo test --manifest-path engine/Cargo.toml --locked
python3 build.py
node tests/wasm_smoke.mjs
node tests/practice_state.mjs
```

Add the scenario check after Phase 3:

```sh
node tests/scenarios_smoke.mjs
```

Complete this browser checklist before each release:

1. Play a normal game with all practice tools off.
2. Repeat the core flows in worker and main-thread modes.
3. Request and clear every overlay with mouse and keyboard.
4. Undo during and after each kind of practice search.
5. Load, retry, undo, and exit every scenario.
6. Check screen-reader labels, focus order, contrast, and reduced motion.
7. Open the generated `index.html` offline.
8. Confirm that no practice request changes the game without an explicit play action.

## Main risks and responses

| Risk | Response |
| --- | --- |
| MCTS estimates give false confidence | Label estimates, require visits, test value perspective, and calibrate thresholds |
| A stale search changes a newer board | Use generation and position keys, and rebuild after worker cancellation |
| A scenario loses rules state | Use legal setup-move sequences and validate the full resulting state |
| The engine is weak at a selected tactic | Test each scenario and replace or adjust positions that do not teach the goal |
| Extra searches hurt responsiveness | Keep tools opt-in, cap main-thread work, and measure each phase |
| Overlays exclude some players | Use text and shapes as well as color, and test keyboard and screen-reader flows |

## First release definition

The first practice release includes Phases 0 through 3 with three to five validated scenarios.

Phase 4 needs evaluation calibration before release. Phase 5 remains optional until its teaching value and performance cost are known.
