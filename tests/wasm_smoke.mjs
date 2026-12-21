import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const html = await readFile(new URL('../index.html', import.meta.url), 'utf8');
assert(!html.includes('__WASM_BASE64__'), 'build placeholder must be replaced');
const match = html.match(/var WASM_BASE64 = `([A-Za-z0-9+/=]+)`;/);
assert(match, 'embedded Wasm payload not found');

const bytes = Buffer.from(match[1], 'base64');
const module = new WebAssembly.Module(bytes);
assert.equal(WebAssembly.Module.imports(module).length, 0, 'Wasm must be self-contained');
const instance = await WebAssembly.instantiate(module, {});
const go = instance.exports;

function board() {
  const ptr = go.go_board_ptr() >>> 0;
  return new Uint8Array(go.memory.buffer, ptr, 81).slice();
}

function playAll(moves) {
  for (const move of moves) assert.equal(go.go_play(move), 1, `move ${move}`);
}

// Initial state and a real capture through the embedded module.
go.go_reset(1);
assert.equal(go.go_version(), 100);
assert.equal(go.go_turn(), 1);
assert.equal(go.go_move_number(), 0);
assert(board().every((point) => point === 0));
playAll([39, 40, 41, 81, 31, 81, 49]);
assert.equal(board()[40], 0);
assert.equal(go.go_captures(1), 1);
assert.equal(go.go_captures(2), 0);
assert.equal(go.go_move_number(), 7);

// Suicide and immediate ko recapture are rejected.
go.go_reset(2);
playAll([0, 39, 1, 41, 2, 31, 3, 49]);
assert.equal(go.go_play(40), 0);
go.go_reset(3);
playAll([30, 31, 38, 41, 48, 49, 40, 39]);
assert.equal(go.go_play(40), 0);

// Two passes score the empty board as a 6.5-point White win.
go.go_reset(4);
playAll([81, 81]);
assert.equal(go.go_game_over(), 1);
assert.equal(go.go_winner(), 2);
assert.equal(go.go_margin_x2(), -13);
assert.equal(go.go_play(0), -1);

// The actual Wasm AI returns, plays, and reproduces a legal move.
go.go_reset(5);
const first = go.go_genmove(64, 12345);
assert(first >= 0 && first <= 81);
assert.equal(go.go_last_move(), first);
assert.equal(go.go_move_number(), 1);
if (first !== 81) assert.equal(board()[first], 1);
go.go_reset(5);
assert.equal(go.go_genmove(64, 12345), first);

// Play a complete AI-vs-AI game using only the final HTML's embedded Wasm.
go.go_reset(6);
let moves = 0;
while (!go.go_game_over() && moves < 400) {
  const move = go.go_genmove(48, 700 + moves);
  assert(move >= 0 && move <= 81, `AI returned ${move}`);
  assert.equal(go.go_last_move(), move);
  moves += 1;
}
assert.equal(go.go_game_over(), 1, 'AI self-play must terminate');
assert([1, 2, 3].includes(go.go_winner()));
assert.equal(go.go_margin_x2() % 2 === 0, false, '6.5 komi produces half-point margins');
assert(board().every((point) => point <= 2));

console.log(`Wasm smoke test passed (${bytes.length} bytes; self-play: ${moves} moves).`);
