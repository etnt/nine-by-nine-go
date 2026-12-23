# Practice mode

architecture is ideal for adding practice tools because you already have MCTS with PUCT/RAVE, 3×3 pattern heuristics, Zobrist hashing, and a Web Worker running off the main UI thread.
Because your engine already calculates win rates, visit counts, and local tactical heuristics (captures, atari, self-atari), you can expose that data to the UI without needing a heavy neural network.

1. Real-Time "Blunder & Win-Rate" Coach (Easiest & Highest Impact)

Since you already have an Undo (U) shortcut, you can turn your MCTS search into an interactive coach that catches mistakes the moment you make them.
• How it works: After the AI finishes its search for your opponent's turn, inspect the root win-rate from the MCTS tree. Compare it to the win-rate before your last move.
• UI Feedback: If your move caused your win probability to drop by more than ~15–20%, pop up a non-intrusive banner: "Blunder detected! Your win chance dropped from 58% to 32%."
• Actionable Practice: Add a "Show Best Move & Undo" button on that alert that highlights the top MCTS child node from the previous board state and rewinds the game so you can immediately try the better continuation.

2. "Hint / Candidate Moves" Overlay (Top-3 Heatmap)

Beginners often struggle to see where the "big" moves or urgent fights are on 9×9. Your MCTS engine already ranks moves by visit count and win rate.
• How it works: Add a "Hint" (H) toggle that runs a quick 1,800-simulation search for your color in the Web Worker and exports the top 3 root children (coordinates + win-rate %) across your C ABI.
• UI Feedback: Render subtle translucent circles (e.g., green for #1, yellow for #2 and #3) on those intersections with their win-rate percentage inside. It teaches you how to balance local fighting with center influence without spoiling the game unless you ask for it.


3. Territory & Liberty Vision Toggle

Your README notes that "Dead stones are not marked or removed automatically. Capture them before passing"—which is actually a huge learning hurdle for beginners who don't know when a game is truly over or which groups are in danger.
• Liberty Counter: Since your Rust engine already computes liberties via flood fill, add a toggleable "Tactical Vision" overlay that puts a small red dot or pulsing border on any group with 1 liberty (atari) or 2 liberties—training you to spot self-atari and cutting points before you fall into them.
• Influence / Territory Estimator: Run 200 fast playouts from the current position and track how often each of the 81 intersections ends up owned by Black vs. White. Render subtle light/dark shading on the board so you can visually see how your moves claim territory in real time.

4. Interactive Tsumego (Life & Death) / Scenario Loader

Because your board state is just an 81-cell array and you enforce superko/captures cleanly, you can add a "Practice Scenarios" dropdown in src/template.html.
• Curated Scenarios: Store 10–15 classic 9×9 positions as compact strings (e.g., "Survive the 3-3 Invasion", "Escape the Center Cut", "Endgame Ko Fight").
• How it plays: Load the 81-cell preset into Wasm memory and set the AI to Hard (4,500 simulations). Because MCTS excels at tactical life-and-death reading on a 9×9 board, your engine will punish bad moves instantly, letting you drill specific weak spots over and over.


Suggested Implementation Order

If you want the best return on effort in your Rust + Wasm codebase:

Priority	Feature	Rust / Wasm Changes Needed
1
	Hint Overlay (H key)	Export top 3 root moves & win rates from the existing MCTS root node.
2
	Blunder Alert + Auto-Undo	Track previous turn's root win rate in JS; trigger alert on sharp drops.
3
	Atari / Low-Liberty Highlight	Export the flood-fill liberty count array alongside the 81-cell board.
4
	Scenario / Tsumego Presets	Add a load_board(ptr, turn) C ABI function to initialize custom states.
