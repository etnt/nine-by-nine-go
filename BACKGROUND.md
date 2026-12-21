# 9x9 Go game

To build a strong 9x9 Go opponent in Rust/WebAssembly, use Monte Carlo Tree Search (MCTS) paired with a lightweight Convolutional Neural Network (CNN) or ResNet for policy and value estimation (the AlphaZero architecture).

1. Core Search & Evaluation Algorithms

• Monte Carlo Tree Search (MCTS) with PUCT: Standard Alpha-Beta pruning fails in Go due to the high branching factor and difficulty of writing a static evaluation function. Use MCTS with the PUCT (Predictor + Upper Confidence Bounds applied to Trees) selection formula to balance exploring new moves with exploiting high-value lines.
• Dual-Head Neural Network (Policy + Value): Instead of slow random rollouts (playouts), use a small neural network that takes the 9x9 board state (plus history/turn planes) and outputs:
	• Policy Head: A probability distribution over the 82 possible moves (81 intersections + pass) to guide MCTS exploration.
	• Value Head: A scalar between -1 and 1 predicting the win probability from the current state, replacing traditional rollouts.
• Alternative (No Neural Net): If you want zero external model weights and a tiny WASM binary, use MCTS with RAVE (Rapid Action Value Estimation) and heavy playouts (rollouts biased by 3x3 local patterns, Atari escapes, and capture heuristics). This is much faster to implement in pure Rust, though significantly weaker than a neural approach.

2. Board Representation & Optimization (Rust)

In WASM, memory allocation and inference speed are your main bottlenecks.
• Bitboards (u128): A 9x9 board has 81 intersections, which fits completely inside a single Rust u128 integer. Representing black stones, white stones, and empty intersections as u128 bitmasks allows you to compute liberties, captures, and legal moves using ultra-fast bitwise operations.
• Zobrist Hashing: Use 64-bit Zobrist hashes to detect Ko and superko violations in O(1) time, and to cache evaluated positions in a transposition table.
• Arena Allocation: Pre-allocate MCTS tree nodes in a flat Vec<Node> using indices (usize) instead of Box or Rc/Arc pointers. This avoids heap fragmentation, improves CPU cache locality, and plays nicely with Rust's borrow checker.


3. Executing Neural Inference in WASM

Running a neural network inside a browser requires keeping the model small (e.g., 4–6 residual blocks with 32–64 channels) and leveraging browser-native acceleration:
• Pure Rust Inference (burn or ort / ONNX Runtime Web): You can compile a tiny network directly into WASM using pure Rust crates like burn (with the ndarray backend) or tract.
• WebGPU / WebGL Offloading: For stronger networks, run the MCTS tree traversal in Rust/WASM, and pass batches of leaf nodes out to JavaScript to run inference via ONNX Runtime Web (WebGPU/WASM SIMD) or TensorFlow.js.
• Virtual Loss & Batching: Because GPU/WebGPU calls have overhead, evaluate MCTS leaf nodes in batches (e.g., batch size 8 or 16) using Virtual Loss to temporarily penalize threads traversing the same path so your search explores diverse branches simultaneously.

4. Browser-Specific Architecture

• Web Workers: Run the Rust/WASM engine inside a dedicated Web Worker so heavy MCTS simulations do not freeze the browser's main UI thread.
• WASM SIMD (simd128): Compile your Rust code with -C target-feature=+simd128 enabled so matrix multiplications and bitboard operations utilize 128-bit vector instructions in modern browsers.

To build a strong browser-based 9x9 Go engine, the best practical stack is KataGo’s compact neural architectures paired with burn or tract in Rust.

1. Open-Source Weights & Network Architectures

Standard KataGo networks (like b18c384 or b28c512) are tens to hundreds of megabytes, which is too heavy for quick browser downloads. Instead, target smaller ResNet footprints:
• KataGo b6c64 or b6c96 (6 residual blocks, 64–96 channels): On a 9x9 board, a b6c64 network is only ~1.5–2 MB (or < 600 KB when quantized to INT8), runs in under a millisecond per evaluation in WASM, and easily plays at strong amateur dan level with a few hundred MCTS playouts.
• KataGo Finetuned 9x9 & Extra Networks: You can find official 9x9-finetuned networks and lightweight community models (such as the Lionffen b6c64 small network) on the KataGo Extra Networks page.
• Pre-converted ONNX Models: If you want to skip writing a custom KataGo .bin.gz parser, check repositories like Kaya on Hugging Face, which provide KataGo networks pre-exported to .fp32.onnx and .uint8.onnx formats. Note that KataGo models expect two input tensors: spatial board features ([batch, 22, 9, 9]) and global game state features like komi and rules ([batch, 19]).


2. Recommended Rust Crates for WASM


Purpose	Recommended Crate	Why It Fits WASM
Pure-Rust ML (CPU/WebGPU)
	burn (burn-ndarray or burn-wgpu)	Compiles cleanly to wasm32-unknown-unknown, supports burn-onnx for importing ONNX models, and lets you swap between SIMD CPU and WebGPU backends with a single type parameter.
Lightweight ONNX Runtime
	tract-onnx	Pure Rust, zero C++ dependencies, tiny binary footprint, and executes ONNX graphs efficiently on WASM CPU without external JS glue.
Minimalist Tensor Ops
	candle-core	Hugging Face’s lightweight framework; ideal if you want to define the 6-block ResNet directly in Rust and load weights from .safetensors.
WASM Bindings & Concurrency
	wasm-bindgen + web-sys	Essential for exposing your MCTS engine to JS and running it inside a Web Worker so search doesn't block UI rendering.
Fast Hashing & RNG
	rand_xoshiro + rustc-hash	Xoshiro256PlusPlus is deterministic and very fast in WASM; FxHashMap speeds up transposition table lookups for Ko/superko detection.



3. Practical Implementation Tips

• Skip heavy frameworks if size is critical: If you only need inference for a fixed b6c64 ResNet, writing a custom ~200-line forward pass in pure Rust using flat Vec<f32> buffers and std::arch::wasm32 (v128 SIMD intrinsics) eliminates ML framework overhead and keeps your .wasm binary well under 300 KB.
• Batch size = 1 for pure CPU WASM: Unlike desktop GPUs, WASM CPU execution does not benefit much from batching MCTS leaf nodes. Run single-board evaluations (batch = 1) with a standard PUCT tree search unless you offload inference to burn-wgpu or ONNX Runtime Web's WebGPU backend.
• KataGo Input Planes: Remember that KataGo models require specific feature planes (stone positions, liberties, ladder status, Ko history) rather than just raw board stones. Implementing accurate ladder detection in your Rust board state is critical—without it, KataGo weights will misread basic capturing races.

