import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';

const html = await readFile(new URL('../index.html', import.meta.url), 'utf8');
assert(!html.includes('__WASM_BASE64__'), 'Wasm placeholder must be replaced');
assert(!html.includes('__PRACTICE_JS__'), 'practice placeholder must be replaced');
assert(!html.includes('__SCENARIOS_JSON__'), 'scenario placeholder must be replaced');
const inlineScripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)];
assert.equal(inlineScripts.length, 2, 'expected practice and game scripts');
for (const [index, script] of inlineScripts.entries()) {
  new vm.Script(script[1], { filename: `inline-${index + 1}.js` });
}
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

function liberties() {
  const ptr = go.go_liberties_ptr() >>> 0;
  return new Uint8Array(go.memory.buffer, ptr, 81).slice();
}

function playAll(moves) {
  for (const move of moves) assert.equal(go.go_play(move), 1, `move ${move}`);
}

function positionHash() {
  return [go.go_position_hash_lo(), go.go_position_hash_hi()];
}

function analysisReport() {
  if (go.go_analysis_move_number() < 0) return null;
  const count = go.go_analysis_child_count();
  const children = [];
  for (let index = 0; index < count; index++) {
    children.push({
      move: go.go_analysis_child_move(index),
      visits: go.go_analysis_child_visits(index),
      winRate: go.go_analysis_child_win_rate_x10000(index)
    });
  }
  return {
    positionHash: [go.go_analysis_position_hash_lo(), go.go_analysis_position_hash_hi()],
    moveNumber: go.go_analysis_move_number(),
    turn: go.go_analysis_turn(),
    simulations: go.go_analysis_simulations(),
    bestMove: go.go_analysis_best_move(),
    rootVisits: go.go_analysis_root_visits(),
    rootWinRate: go.go_analysis_root_win_rate_x10000(),
    children
  };
}

function territoryReport() {
  if (go.go_territory_move_number() < 0) return null;
  const black = [];
  const white = [];
  for (let point = 0; point < 81; point++) {
    black.push(go.go_territory_black(point));
    white.push(go.go_territory_white(point));
  }
  return {
    positionHash: [go.go_territory_position_hash_lo(), go.go_territory_position_hash_hi()],
    moveNumber: go.go_territory_move_number(),
    turn: go.go_territory_turn(),
    samples: go.go_territory_samples(),
    black,
    white
  };
}

// Initial state and a real capture through the embedded module.
go.go_reset(1);
assert.equal(go.go_version(), 140);
assert.equal(go.go_turn(), 1);
assert.equal(go.go_move_number(), 0);
assert(board().every((point) => point === 0));
playAll([39, 40, 41, 81, 31, 81, 49]);
assert.equal(board()[40], 0);
assert.equal(go.go_captures(1), 1);
assert.equal(go.go_captures(2), 0);
assert.equal(go.go_move_number(), 7);

// Liberty reports cover low-liberty groups, captures, and stable storage.
go.go_reset(7);
const libertyPointer = go.go_liberties_ptr() >>> 0;
assert(liberties().every((value) => value === 0));
playAll([39, 40, 41, 81]);
assert.equal(liberties()[40], 2);
playAll([31, 81]);
assert.equal(liberties()[40], 1);
playAll([49]);
assert.equal(board()[40], 0);
assert.equal(liberties()[40], 0);
assert.equal(go.go_liberties_ptr() >>> 0, libertyPointer);
go.go_reset(7);
playAll([40]);
assert.equal(liberties()[40], 3, 'four center liberties use the capped value');
assert.equal(go.go_liberties_ptr() >>> 0, libertyPointer);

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
assert.equal(go.go_analyze(8, 1), 0, 'analysis must refuse a finished game');
assert.equal(go.go_territory(8, 1), 0, 'territory must refuse a finished game');

// The actual Wasm AI returns, plays, and reproduces a legal move.
go.go_reset(5);
const first = go.go_genmove(64, 12345);
assert.equal(first, 3, 'normal move selection must stay unchanged');
assert(first >= 0 && first <= 81);
assert.equal(go.go_last_move(), first);
assert.equal(go.go_move_number(), 1);
if (first !== 81) assert.equal(board()[first], 1);
go.go_reset(5);
assert.equal(go.go_genmove(64, 12345), first);

// Practice analysis is deterministic, legal, and non-mutating.
go.go_reset(5);
const hashBeforeAnalysis = positionHash();
assert.equal(go.go_analyze(64, 12345), 1);
const firstReport = analysisReport();
assert(firstReport);
assert.equal(firstReport.moveNumber, 0);
assert.equal(firstReport.turn, 1);
assert.equal(firstReport.simulations, 64);
assert.equal(firstReport.rootVisits, 64);
assert.deepEqual(firstReport.positionHash, hashBeforeAnalysis);
assert.deepEqual(positionHash(), hashBeforeAnalysis);
assert.equal(go.go_move_number(), 0);
assert.equal(go.go_turn(), 1);
assert(board().every((point) => point === 0));
assert(firstReport.rootWinRate >= 0 && firstReport.rootWinRate <= 10000);
assert(firstReport.children.length > 0);
go.go_liberties_ptr();
assert.deepEqual(analysisReport(), firstReport, 'liberty reads must not invalidate analysis');
for (const child of firstReport.children) {
  assert(child.move >= 0 && child.move <= 81);
  assert.equal(go.go_is_legal(child.move), 1);
  assert(child.visits > 0);
  assert(child.winRate >= 0 && child.winRate <= 10000);
}
assert.equal(go.go_is_legal(firstReport.bestMove), 1);
go.go_reset(5);
assert.equal(analysisReport(), null, 'reset must invalidate practice analysis');
assert.equal(go.go_analyze(64, 12345), 1);
assert.deepEqual(analysisReport(), firstReport);
assert.equal(go.go_play(0), 1);
assert.equal(analysisReport(), null, 'a move must invalidate practice analysis');

// Territory estimates are deterministic, bounded, and non-mutating.
go.go_reset(5);
const hashBeforeTerritory = positionHash();
assert.equal(go.go_territory(16, 99), 1);
const firstTerritory = territoryReport();
assert(firstTerritory);
assert.equal(firstTerritory.samples, 16);
assert.equal(firstTerritory.moveNumber, 0);
assert.equal(firstTerritory.turn, 1);
assert.deepEqual(firstTerritory.positionHash, hashBeforeTerritory);
assert.deepEqual(positionHash(), hashBeforeTerritory);
assert.equal(go.go_move_number(), 0);
assert(board().every((point) => point === 0));
for (let point = 0; point < 81; point++) {
  assert(firstTerritory.black[point] + firstTerritory.white[point] <= 16);
}
go.go_reset(5);
assert.equal(territoryReport(), null, 'reset must invalidate territory estimates');
assert.equal(go.go_territory(16, 99), 1);
assert.deepEqual(territoryReport(), firstTerritory);
assert.equal(go.go_play(0), 1);
assert.equal(territoryReport(), null, 'a move must invalidate territory estimates');

// Exercise the same self-contained factory that the browser and worker use.
const factoryStart = html.indexOf('  function engineOpsFactory(wasm) {');
const factoryEnd = html.indexOf('\n  /* ============================================================\n     Worker body', factoryStart);
assert(factoryStart >= 0 && factoryEnd > factoryStart, 'browser engine factory not found');
const factorySource = html.slice(factoryStart, factoryEnd).trim();
const makeOps = vm.runInThisContext(`(${factorySource})`, { filename: 'engineOpsFactory.js' });
const ops = makeOps(go);
ops.reset(5);
const snapshotBeforeAnalysis = ops.state();
const wrappedAnalysis = ops.analyze(64, 12345);
assert.equal(wrappedAnalysis.status, 1);
assert(wrappedAnalysis.report);
assert.equal(wrappedAnalysis.report.positionHash, snapshotBeforeAnalysis.positionHash);
assert.equal(wrappedAnalysis.report.moveNumber, snapshotBeforeAnalysis.moveNumber);
assert.equal(wrappedAnalysis.report.turn, snapshotBeforeAnalysis.turn);
assert(wrappedAnalysis.report.children.length > 0);
assert.deepEqual(ops.state(), snapshotBeforeAnalysis, 'browser analysis must not mutate the snapshot');
assert.equal(ops.play(wrappedAnalysis.report.bestMove), 1);
assert.equal(ops.state().moveNumber, 1);

// Exercise the serialized worker body and its analyze dispatch.
const workerStart = html.indexOf('  function engineWorkerBody() {');
const workerEnd = html.indexOf('\n  /* ============================================================\n     Engine client', workerStart);
assert(workerStart >= 0 && workerEnd > workerStart, 'worker body not found');
const workerSource = html.slice(workerStart, workerEnd).trim();
const workerContext = {
  self: { postMessage() {} },
  makeOps,
  WebAssembly,
  atob: (value) => Buffer.from(value, 'base64').toString('binary')
};
vm.createContext(workerContext);
vm.runInContext(`(${workerSource})();`, workerContext, { filename: 'engineWorkerBody.js' });

function callWorker(message) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`Worker timed out: ${message.type}`)), 10000);
    workerContext.self.postMessage = (data) => {
      if (data.type === 'fatal') {
        clearTimeout(timer);
        reject(new Error(data.error));
        return;
      }
      if (data.type === 'ready' || (data.type === 'reply' && data.id === message.id)) {
        clearTimeout(timer);
        resolve(data);
      }
    };
    workerContext.self.onmessage({ data: message });
  });
}

const plain = (value) => JSON.parse(JSON.stringify(value));
const ready = await callWorker({ type: 'init', seed: 5, wasm: match[1] });
assert.equal(ready.type, 'ready');
const workerBefore = await callWorker({ type: 'call', id: 1, method: 'state', args: [] });
const workerAnalysis = await callWorker({
  type: 'call', id: 2, method: 'analyze', args: [64, 12345]
});
assert.equal(workerAnalysis.ok, true);
assert.equal(workerAnalysis.result.status, 1);
assert(workerAnalysis.result.report.children.length > 0);
assert.equal(workerAnalysis.result.report.positionHash, workerBefore.result.positionHash);
const workerTerritory = await callWorker({
  type: 'call', id: 3, method: 'territory', args: [16, 99]
});
assert.equal(workerTerritory.ok, true);
assert.equal(workerTerritory.result.status, 1);
assert.equal(workerTerritory.result.report.samples, 16);
assert.equal(workerTerritory.result.report.positionHash, workerBefore.result.positionHash);
assert(workerTerritory.result.report.black.length === 81);
const workerAfter = await callWorker({ type: 'call', id: 4, method: 'state', args: [] });
assert.deepEqual(plain(workerAfter.result), plain(workerBefore.result));

// 13x13 mode uses 169 points and pass value 169.
go.go_reset_size(9, 13);
assert.equal(go.go_board_size(), 13);
assert.equal(go.go_is_legal(168), 1);
assert.equal(go.go_is_legal(169), 1);
assert.equal(go.go_is_legal(170), 0);
const board13 = new Uint8Array(go.memory.buffer, go.go_board_ptr() >>> 0, 169).slice();
assert.equal(board13.length, 169);
assert(board13.every((point) => point === 0));
playAll([71, 84, 83, 169, 85, 169, 97]);
assert.equal(go.go_captures(1), 1);
const board13After = new Uint8Array(go.memory.buffer, go.go_board_ptr() >>> 0, 169);
assert.equal(board13After[84], 0);
const first13 = go.go_genmove(64, 12345);
assert(first13 >= 0 && first13 <= 169);
assert.equal(go.go_last_move(), first13);
go.go_reset_size(9, 13);
assert.equal(go.go_territory(8, 7), 1);
assert(go.go_territory_black(168) <= 8);
assert.equal(go.go_analyze(64, 12345), 1);
assert(analysisReport().children.length > 0);
for (const child of analysisReport().children) {
  assert(child.move >= 0 && child.move <= 169);
}

const workerReset13 = await callWorker({
  type: 'call', id: 5, method: 'reset', args: [5, 13]
});
assert.equal(workerReset13.ok, true);
assert.equal(workerReset13.result.board.length, 169);
const workerTerritory13 = await callWorker({
  type: 'call', id: 6, method: 'territory', args: [8, 99]
});
assert.equal(workerTerritory13.ok, true);
assert.equal(workerTerritory13.result.report.black.length, 169);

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
