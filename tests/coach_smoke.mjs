import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const Practice = require('../src/practice.js');
const html = await readFile(new URL('../index.html', import.meta.url), 'utf8');
const match = html.match(/var WASM_BASE64 = `([A-Za-z0-9+/=]+)`;/);
const { instance } = await WebAssembly.instantiate(Buffer.from(match[1], 'base64'), {});
const go = instance.exports;
const options = { threshold: 1000, minVisits: 20 };

function currentReport() {
  const children = [];
  const count = go.go_analysis_child_count();
  for (let index = 0; index < count; index++) {
    children.push({
      move: go.go_analysis_child_move(index),
      visits: go.go_analysis_child_visits(index),
      winRate: go.go_analysis_child_win_rate_x10000(index)
    });
  }
  return {
    positionHash: [go.go_analysis_position_hash_lo(), go.go_analysis_position_hash_hi()].join(':'),
    moveNumber: go.go_analysis_move_number(),
    turn: go.go_analysis_turn(),
    rootWinRate: go.go_analysis_root_win_rate_x10000(),
    rootVisits: go.go_analysis_root_visits(),
    bestMove: go.go_analysis_best_move(),
    simulations: go.go_analysis_simulations(),
    children
  };
}

function analyze(setup, seed) {
  go.go_reset(seed);
  for (const move of setup) assert.equal(go.go_play(move), 1);
  assert.equal(go.go_analyze(1800, seed), 1);
  return currentReport();
}

function evaluate(setup, seed, chosenMove) {
  const pre = analyze(setup, seed);
  assert.equal(go.go_is_legal(chosenMove), 1);
  assert.equal(go.go_play(chosenMove), 1);
  if (go.go_game_over()) {
    const evaluation = Practice.reviewFinishedMove(pre, chosenMove, {
      over: 1,
      winner: go.go_winner()
    }, 1, options);
    return { pre, post: null, evaluation };
  }
  assert.equal(go.go_analyze(1800, seed), 1);
  const post = currentReport();
  const evaluation = Practice.reviewMoveWithReply(pre, post, chosenMove, options);
  return { pre, post, evaluation };
}

function evaluateOpening(seed, kind) {
  const pre = analyze([], seed);
  const move = kind === 'best' ? pre.bestMove : kind === 'pass' ? 81 : 0;
  assert.equal(go.go_play(move), 1);
  assert.equal(go.go_analyze(1800, seed), 1);
  const post = currentReport();
  const evaluation = Practice.reviewMoveWithReply(pre, post, move, options);
  return { pre, post, evaluation };
}

for (let seed = 1; seed <= 6; seed++) {
  assert.equal(evaluateOpening(seed, 'best').evaluation, null, `engine choice must stay quiet in seed ${seed}`);
  assert(evaluateOpening(seed, 'pass').evaluation, `pass must be reviewed in seed ${seed}`);
  assert(evaluateOpening(seed, 'corner').evaluation, `corner move must be reviewed in seed ${seed}`);
}

const lowData = evaluateOpening(12345, 'corner');
assert(lowData.pre.children.find((child) => child.move === 0).visits < 20);
assert(lowData.evaluation, 'follow-up analysis must not depend on pre-move visits for the chosen move');
assert.equal(lowData.evaluation.chosenVisits, 1800);

const finished = evaluate([39, 40, 41, 81, 31, 81], 12345, 81);
assert(finished.evaluation);
assert.equal(finished.evaluation.finished, true);
assert.equal(finished.evaluation.chosenWinRate, 0);

console.log('Coach follow-up calibration test passed (6 opening seeds plus controls).');
