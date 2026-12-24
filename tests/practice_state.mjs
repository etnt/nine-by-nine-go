import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const Practice = require('../src/practice.js');

const snapshot = { positionHash: 'abc123', moveNumber: 4, turn: 2 };
const request = Practice.createRequest(7, snapshot);
assert.equal(Practice.positionKey(snapshot), 'abc123:4:2');
assert.equal(Practice.requestIsCurrent(request, 7, snapshot), true);
assert.equal(Practice.requestIsCurrent(request, 8, snapshot), false);
assert.equal(Practice.requestIsCurrent(request, 7, { ...snapshot, positionHash: 'def456' }), false);
assert.equal(Practice.requestIsCurrent(request, 7, { ...snapshot, moveNumber: 5 }), false);
assert.equal(Practice.requestIsCurrent(request, 7, { ...snapshot, turn: 1 }), false);

const report = {
  positionHash: 'abc123',
  moveNumber: 4,
  turn: 2,
  simulations: 1800,
  children: []
};
assert.equal(Practice.reportMatchesSnapshot(report, snapshot), true);
assert.equal(Practice.reportMatchesSnapshot(report, { ...snapshot, turn: 1 }), false);
assert.equal(Practice.reportMatchesSnapshot(null, snapshot), false);

const children = [
  { move: 40, visits: 10, winRate: 5000 },
  { move: 3, visits: 20, winRate: 4000 },
  { move: 8, visits: 20, winRate: 6000 },
  { move: 2, visits: 20, winRate: 6000 }
];
const ranked = Practice.rankChildren(children);
assert.deepEqual(ranked.map((child) => child.move), [2, 8, 3, 40]);
assert.deepEqual(children.map((child) => child.move), [40, 3, 8, 2], 'ranking must not mutate input');

assert.equal(Practice.minimumVisits({ simulations: 1800 }), 18);
assert.equal(Practice.minimumVisits({ simulations: 600 }), 6);
assert.equal(Practice.minimumVisits({ simulations: 64 }), 4);
assert.equal(Practice.minimumVisits({ simulations: 0 }), 4);

const hintReport = {
  simulations: 1800,
  children: [
    { move: 40, visits: 17, winRate: 9000 },
    { move: 3, visits: 18, winRate: 5000 },
    { move: 81, visits: 30, winRate: 4000 },
    { move: 8, visits: 20, winRate: -1 },
    { move: 2, visits: 22, winRate: 6000 },
    { move: 4, visits: 21, winRate: 5500 }
  ]
};
assert.deepEqual(
  Practice.hintCandidates(hintReport).map((child) => child.move),
  [81, 2, 4],
  'hints must apply visit thresholds, ranking, and the three-move limit'
);
assert.deepEqual(Practice.hintCandidates(hintReport, 2).map((child) => child.move), [81, 2]);
assert.deepEqual(Practice.hintCandidates(null), []);
assert.deepEqual(
  Practice.hintCandidates({ simulations: 1800, children: [children[0]] }).map((child) => child.move),
  [],
  'low-visit children must not produce an estimate'
);

assert.deepEqual(
  Practice.hintCandidates(hintReport, 3, 3).map((child) => child.move),
  [3, 81, 2],
  'a focused engine choice must appear first when it has enough visits'
);
assert.equal(Practice.coachMinimumVisits({ simulations: 1800 }), 20);
assert.equal(Practice.coachMinimumVisits({ simulations: 10000 }), 100);

const reviewReport = {
  bestMove: 81,
  simulations: 1800,
  children: [
    { move: 40, visits: 100, winRate: 4000 },
    { move: 81, visits: 100, winRate: 5500 }
  ]
};
const review = Practice.reviewMove(reviewReport, 40, { threshold: 1500, minVisits: 20 });
assert(review, 'a drop at the threshold must produce a review');
assert.equal(review.bestMove, 81, 'pass must work as the engine choice');
assert.equal(review.drop, 1500);
assert.equal(Practice.reviewMove(reviewReport, 40, { threshold: 1501, minVisits: 20 }), null);
assert.equal(Practice.reviewMove(reviewReport, 40, { threshold: 1500, minVisits: 101 }), null);
assert.equal(Practice.reviewMove(reviewReport, 81, { threshold: 1500, minVisits: 20 }), null);
assert.equal(Practice.reviewMove({ ...reviewReport, bestMove: 2 }, 40, { threshold: 0, minVisits: 20 }), null);

const mistake = Practice.postmortemMistake(reviewReport, 40, 3, snapshot, { minVisits: 20 });
assert(mistake, 'a post-mortem entry must use the same search data as a review');
assert.equal(mistake.ply, 3);
assert.equal(mistake.snapshot, snapshot);
assert.equal(mistake.bestMove, 81);
assert.equal(mistake.drop, 1500);
assert.equal(Practice.postmortemMistake(reviewReport, 40, 3, snapshot, { minVisits: 101 }), null);
const rankedMistakes = Practice.rankMistakes([
  { ply: 4, drop: 2000 },
  { ply: 2, drop: 4000 },
  { ply: 1, drop: 900 },
  { ply: 6, drop: 4000 }
], 1000, 8);
assert.deepEqual(rankedMistakes.map((item) => item.ply), [2, 6, 4]);

const preReplyReport = {
  positionHash: 'pre', moveNumber: 0, turn: 1, rootWinRate: 6000,
  bestMove: 40, simulations: 1800,
  children: [
    { move: 0, visits: 1, winRate: 0 },
    { move: 40, visits: 100, winRate: 6000 }
  ]
};
const postReplyReport = {
  positionHash: 'post', moveNumber: 1, turn: 2,
  rootWinRate: 7000, rootVisits: 1800, simulations: 1800, children: []
};
const replyReview = Practice.reviewMoveWithReply(preReplyReport, postReplyReport, 0, {
  threshold: 1000, minVisits: 20
});
assert(replyReview, 'a follow-up search must evaluate a move with little pre-move data');
assert.equal(replyReview.chosenWinRate, 3000);
assert.equal(replyReview.drop, 3000);
assert.equal(replyReview.chosenVisits, 1800);
assert.equal(Practice.reviewMoveWithReply(preReplyReport, {
  ...postReplyReport, rootVisits: 10
}, 0, { threshold: 1000, minVisits: 20 }), null);
assert.equal(Practice.reviewMoveWithReply(preReplyReport, {
  ...postReplyReport, turn: 1
}, 0, { threshold: 1000, minVisits: 20 }), null);
assert.equal(Practice.reviewMoveWithReply(preReplyReport, {
  ...postReplyReport, rootWinRate: 5000
}, 0, { threshold: 7000, minVisits: 20 }), null);
const finishedReview = Practice.reviewFinishedMove(
  preReplyReport, 0, { over: 1, winner: 2 }, 1,
  { threshold: 1000, minVisits: 20 }
);
assert(finishedReview);
assert.equal(finishedReview.chosenWinRate, 0);
assert.equal(finishedReview.finished, true);
assert.equal(Practice.reviewFinishedMove(
  preReplyReport, 40, { over: 1, winner: 1 }, 1,
  { threshold: 1000, minVisits: 20 }
), null);

const territoryReport = {
  samples: 200,
  black: Array(81).fill(0),
  white: Array(81).fill(0)
};
territoryReport.black[0] = 50;
territoryReport.white[0] = 50;
territoryReport.black[1] = 100;
territoryReport.white[1] = 25;
territoryReport.white[2] = 200;
assert.deepEqual(Practice.territoryPoint(territoryReport, 0), {
  black: 25, white: 25, neutral: 50, owner: 0, strength: 0.25
});
assert.deepEqual(Practice.territoryPoint(territoryReport, 1), {
  black: 50, white: 13, neutral: 37, owner: 1, strength: 0.5
});
assert.equal(Practice.territoryPoint(territoryReport, 2).owner, 2);
assert.equal(Practice.territoryPoint(territoryReport, 81), null);
assert.equal(Practice.territoryPoint({ ...territoryReport, samples: 0 }, 0), null);
assert.deepEqual(Practice.territorySummary(territoryReport), {
  black: 1, white: 2, neutral: 97, samples: 200
});

assert.equal(Practice.turnAt(0, 1), 1);
assert.equal(Practice.turnAt(1, 1), 2);
assert.equal(Practice.turnAt(0, 2), 2);
assert.equal(Practice.turnAt(1, 2), 1);
assert.equal(Practice.countHumanMoves([40, 81, 50], 1, 1), 2);
assert.equal(Practice.countHumanMoves([81, 40], 2, 2), 1);

const startSnapshot = {
  board: Array(81).fill(0), liberties: Array(81).fill(0),
  captures: [0, 0], over: 0, winner: 0
};
const captureSnapshot = { ...startSnapshot, captures: [1, 0] };
assert.equal(Practice.evaluateScenario(
  { type: 'capture', player: 1, count: 1 }, captureSnapshot, startSnapshot, 1), 'success');
assert.equal(Practice.evaluateScenario(
  { type: 'capture', player: 1, count: 1 }, startSnapshot, startSnapshot, 0), '');
assert.equal(Practice.evaluateScenario(
  { type: 'capture', player: 1, count: 1 }, { ...startSnapshot, over: 1 }, startSnapshot, 1), 'failure');
assert.equal(Practice.evaluateScenario(
  { type: 'capture', player: 1, count: 1, turns: 1 }, startSnapshot, startSnapshot, 1), 'failure');
assert.equal(Practice.evaluateScenario(
  { type: 'capture', player: 1, count: 1, turns: 1 }, startSnapshot, startSnapshot, 0), '');

const surviveGoal = { type: 'survive', color: 1, points: [40, 41], turns: 1, minLiberties: 2 };
const surviveBoard = Array(81).fill(0);
surviveBoard[40] = 1; surviveBoard[41] = 1;
const surviveLiberties = Array(81).fill(0);
surviveLiberties[40] = 2; surviveLiberties[41] = 2;
const surviveSnapshot = { ...startSnapshot, board: surviveBoard, liberties: surviveLiberties };
assert.equal(Practice.evaluateScenario(surviveGoal, surviveSnapshot, startSnapshot, 1), 'success');
assert.equal(Practice.evaluateScenario(surviveGoal, surviveSnapshot, startSnapshot, 0), '');
assert.equal(Practice.evaluateScenario(surviveGoal, {
  ...surviveSnapshot, liberties: surviveLiberties.map((value, index) => index === 40 ? 1 : value)
}, startSnapshot, 1), 'failure');
assert.equal(Practice.evaluateScenario(surviveGoal, {
  ...surviveSnapshot, board: surviveBoard.map((value, index) => index === 40 ? 0 : value)
}, startSnapshot, 0), 'failure');
assert.equal(Practice.evaluateScenario(
  { type: 'win', color: 2 }, { ...startSnapshot, over: 1, winner: 2 }, startSnapshot, 1), 'success');
assert.equal(Practice.evaluateScenario(
  { type: 'win', color: 2 }, { ...startSnapshot, over: 1, winner: 1 }, startSnapshot, 1), 'failure');
assert.equal(Practice.evaluateScenario(
  { type: 'win', color: 2 }, startSnapshot, startSnapshot, 0), '');

const eyeBoard = Array(81).fill(0);
eyeBoard[1] = 1; eyeBoard[9] = 1;
eyeBoard[3] = 1; eyeBoard[10] = 1; eyeBoard[12] = 1; eyeBoard[20] = 1;
assert.equal(Practice.isSimpleEye(eyeBoard, 0, 1), true);
assert.equal(Practice.isSimpleEye(eyeBoard, 2, 1), false);
assert.equal(Practice.countEyes(eyeBoard, [0, 2, 11], 1), 1);
eyeBoard[2] = 1;
assert.equal(Practice.isSimpleEye(eyeBoard, 11, 1), true);
assert.equal(Practice.countEyes(eyeBoard, [0, 2, 11], 1), 2);
const eyeGoal = { type: 'eyes', color: 1, points: [0, 2, 11], minEyes: 2, turns: 1 };
const eyeSnapshot = { ...startSnapshot, board: eyeBoard };
assert.equal(Practice.evaluateScenario(eyeGoal, eyeSnapshot, startSnapshot, 1), 'success');
assert.equal(Practice.evaluateScenario(eyeGoal, { ...startSnapshot, board: eyeBoard.map((value, index) => index === 2 ? 0 : value) }, startSnapshot, 1), 'failure');

assert.equal(Practice.tacticalLiberty(1, true), 1);
assert.equal(Practice.tacticalLiberty(2, true), 2);
assert.equal(Practice.tacticalLiberty(3, true), 0);
assert.equal(Practice.tacticalLiberty(1, false), 0);
assert.equal(Practice.libertyLabel(1), 'one liberty');
assert.equal(Practice.libertyLabel(2), 'two liberties');
assert.equal(Practice.libertyLabel(3), '');

assert.equal(Practice.formatWinRate(5000), '50%');
assert.equal(Practice.formatWinRate(5855), '59%');
assert.equal(Practice.formatWinRate(10000), '100%');
assert.equal(Practice.formatWinRate(-1), '');
assert.equal(Practice.formatWinRate(10001), '');
assert.equal(Practice.formatWinRate(NaN), '');

console.log('Practice state tests passed.');
