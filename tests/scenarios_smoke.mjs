import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const Practice = require('../src/practice.js');
const scenarios = JSON.parse(await readFile(new URL('../src/scenarios.json', import.meta.url), 'utf8'));
const html = await readFile(new URL('../index.html', import.meta.url), 'utf8');
assert(!html.includes('__SCENARIOS_JSON__'), 'scenario placeholder must be replaced');
const match = html.match(/var WASM_BASE64 = `([A-Za-z0-9+/=]+)`;/);
assert(match, 'embedded Wasm payload not found');
const { instance } = await WebAssembly.instantiate(Buffer.from(match[1], 'base64'), {});
const go = instance.exports;
const chars = ['.', 'b', 'w'];

function snapshot() {
  const boardPointer = go.go_board_ptr() >>> 0;
  const libertyPointer = go.go_liberties_ptr() >>> 0;
  return {
    board: Array.from(new Uint8Array(go.memory.buffer, boardPointer, 81)),
    liberties: Array.from(new Uint8Array(go.memory.buffer, libertyPointer, 81)),
    turn: go.go_turn(),
    moveNumber: go.go_move_number(),
    captures: [go.go_captures(1), go.go_captures(2)],
    passes: go.go_passes(),
    over: go.go_game_over(),
    winner: go.go_winner()
  };
}

function playAll(moves) {
  for (const move of moves) assert.equal(go.go_play(move), 1, `move ${move} was rejected`);
}

function loadSetup(scenario) {
  go.go_reset(1);
  playAll(scenario.setupMoves);
  return snapshot();
}

assert.equal(new Set(scenarios.map((scenario) => scenario.id)).size, scenarios.length, 'scenario ids must be unique');
for (const scenario of scenarios) {
  assert.equal(scenario.expectedBoard.length, 81);
  assert(/^[.bw]{81}$/.test(scenario.expectedBoard));
  const start = loadSetup(scenario);
  assert.equal(scenario.setupMoves.length, scenario.expectedMoveNumber);
  assert.equal(start.moveNumber, scenario.expectedMoveNumber, scenario.id);
  assert.equal(start.turn, scenario.expectedTurn, scenario.id);
  assert.equal(start.turn, scenario.humanColor, `${scenario.id} must end with the human to move`);
  assert.deepEqual(start.captures, scenario.expectedCaptures, scenario.id);
  assert.equal(start.passes, scenario.expectedPasses, scenario.id);
  assert.equal(start.board.map((value) => chars[value]).join(''), scenario.expectedBoard, scenario.id);

  if (scenario.id === 'capture-e5') {
    playAll([49]);
    const result = snapshot();
    assert.equal(result.captures[0], 1);
    assert.equal(Practice.evaluateScenario(scenario.goal, result, start, 1), 'success');
  }

  if (scenario.id === 'save-group') {
    assert.equal(start.liberties[40], 1);
    assert.equal(start.liberties[41], 1);
    playAll([50]);
    const saved = snapshot();
    assert(saved.liberties[40] >= 2 && saved.liberties[41] >= 2);
    assert.equal(Practice.evaluateScenario(
      scenario.goal, saved, start,
      Practice.countHumanMoves([50], start.turn, scenario.humanColor)), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(
      scenario.goal, failed, retryStart,
      Practice.countHumanMoves([81], retryStart.turn, scenario.humanColor)), 'failure');
  }

  if (scenario.id === 'corner-capture') {
    assert([0, 1, 9].every((point) => start.liberties[point] === 1));
    playAll([10]);
    const captured = snapshot();
    assert.equal(captured.captures[0], 3);
    assert.equal(Practice.evaluateScenario(
      scenario.goal, captured, start,
      Practice.countHumanMoves([10], start.turn, scenario.humanColor)), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(
      scenario.goal, failed, retryStart,
      Practice.countHumanMoves([81], retryStart.turn, scenario.humanColor)), 'failure');
  }

  if (scenario.id === 'corner-escape') {
    assert([0, 1, 9].every((point) => start.liberties[point] === 1));
    playAll([10]);
    const saved = snapshot();
    assert([0, 1, 9].every((point) => saved.liberties[point] >= 2));
    assert.equal(Practice.evaluateScenario(
      scenario.goal, saved, start,
      Practice.countHumanMoves([10], start.turn, scenario.humanColor)), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(
      scenario.goal, failed, retryStart,
      Practice.countHumanMoves([81], retryStart.turn, scenario.humanColor)), 'failure');
  }

  if (scenario.id === 'capture-two-center') {
    assert.equal(start.liberties[40], 1);
    assert.equal(start.liberties[41], 1);
    playAll([49]);
    const captured = snapshot();
    assert.equal(captured.captures[0], 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, captured, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'escape-corner-stone') {
    assert.equal(start.liberties[0], 1);
    playAll([9]);
    const saved = snapshot();
    assert(saved.liberties[0] >= 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, saved, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'capture-side-pair') {
    assert.equal(start.liberties[9], 1);
    assert.equal(start.liberties[18], 1);
    playAll([10]);
    const captured = snapshot();
    assert.equal(captured.captures[0], 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, captured, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'escape-edge-group') {
    assert.equal(start.liberties[0], 1);
    assert.equal(start.liberties[9], 1);
    playAll([18]);
    const saved = snapshot();
    assert(saved.liberties[0] >= 2 && saved.liberties[9] >= 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, saved, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'make-two-eyes') {
    assert.equal(Practice.countEyes(start.board, scenario.goal.points, 1), 1);
    playAll([2]);
    const formed = snapshot();
    assert.equal(Practice.countEyes(formed.board, scenario.goal.points, 1), 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, formed, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'capture-corner-stone') {
    assert.equal(start.liberties[0], 1);
    playAll([9]);
    const captured = snapshot();
    assert.equal(captured.captures[0], 1);
    assert.equal(Practice.evaluateScenario(scenario.goal, captured, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'make-two-eyes-side') {
    assert.equal(Practice.countEyes(start.board, scenario.goal.points, 1), 1);
    playAll([6]);
    const formed = snapshot();
    assert.equal(Practice.countEyes(formed.board, scenario.goal.points, 1), 2);
    assert.equal(Practice.evaluateScenario(scenario.goal, formed, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }

  if (scenario.id === 'split-three-point-eye-space') {
    assert.equal(Practice.countEyes(start.board, scenario.goal.points, 1), 1);
    playAll([3]);
    const formed = snapshot();
    assert.equal(Practice.countEyes(formed.board, scenario.goal.points, 1), 3);
    assert.equal(Practice.evaluateScenario(scenario.goal, formed, start, 1), 'success');

    const retryStart = loadSetup(scenario);
    playAll([81]);
    const failed = snapshot();
    assert.equal(Practice.evaluateScenario(scenario.goal, failed, retryStart, 1), 'failure');
  }
}

console.log(`Scenario smoke test passed (${scenarios.length} scenarios).`);
