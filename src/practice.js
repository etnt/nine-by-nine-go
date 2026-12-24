(function (root, factory) {
  'use strict';
  var api = factory();
  if (typeof module === 'object' && module.exports) {
    module.exports = api;
  } else {
    root.Practice = api;
  }
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  function positionKey(snapshot) {
    if (!snapshot) return '';
    return String(snapshot.positionHash || '') + ':' +
      String(Number(snapshot.moveNumber) || 0) + ':' +
      String(Number(snapshot.turn) || 0);
  }

  function createRequest(gen, snapshot) {
    return { gen: Number(gen) || 0, key: positionKey(snapshot) };
  }

  function requestIsCurrent(request, gen, snapshot) {
    return !!request && request.gen === (Number(gen) || 0) &&
      request.key === positionKey(snapshot);
  }

  function reportMatchesSnapshot(report, snapshot) {
    return !!report && !!snapshot &&
      report.positionHash === snapshot.positionHash &&
      Number(report.moveNumber) === Number(snapshot.moveNumber) &&
      Number(report.turn) === Number(snapshot.turn);
  }

  function rankChildren(children) {
    return (children || []).slice().sort(function (a, b) {
      var visits = Number(b.visits) - Number(a.visits);
      if (visits) return visits;
      var rates = Number(b.winRate) - Number(a.winRate);
      if (rates) return rates;
      return Number(a.move) - Number(b.move);
    });
  }

  function minimumVisits(report) {
    var simulations = report ? Number(report.simulations) || 0 : 0;
    return Math.max(4, Math.floor(simulations / 100));
  }

  function hintCandidates(report, limit, focusMove) {
    if (!report) return [];
    var minimum = minimumVisits(report);
    var count = typeof limit === 'number' ? limit : 3;
    var ranked = rankChildren(report.children).filter(function (child) {
      return Number(child.visits) >= minimum &&
        Number(child.winRate) >= 0 && Number(child.winRate) <= 10000 &&
        Number(child.move) >= 0 && Number(child.move) <= 169;
    });
    if (focusMove !== undefined && focusMove !== null) {
      for (var i = 0; i < ranked.length; i++) {
        if (Number(ranked[i].move) === Number(focusMove) && i > 0) {
          ranked.unshift(ranked.splice(i, 1)[0]);
          break;
        }
      }
    }
    return ranked.slice(0, count);
  }

  function childForMove(report, move) {
    if (!report) return null;
    for (var i = 0; i < report.children.length; i++) {
      if (Number(report.children[i].move) === Number(move)) return report.children[i];
    }
    return null;
  }

  function coachMinimumVisits(report) {
    return Math.max(20, minimumVisits(report));
  }

  function reviewMove(report, chosenMove, options) {
    options = options || {};
    var chosen = childForMove(report, chosenMove);
    var best = childForMove(report, report && report.bestMove);
    var minimum = Number(options.minVisits) || 0;
    var threshold = Number(options.threshold) || 0;
    if (!chosen || !best || Number(chosen.visits) < minimum || Number(best.visits) < minimum) {
      return null;
    }
    if (Number(chosen.winRate) < 0 || Number(best.winRate) < 0) return null;
    var drop = Number(best.winRate) - Number(chosen.winRate);
    if (drop < threshold) return null;
    return {
      report: report,
      chosenMove: Number(chosenMove),
      chosenWinRate: Number(chosen.winRate),
      chosenVisits: Number(chosen.visits),
      bestMove: Number(best.move),
      bestWinRate: Number(best.winRate),
      bestVisits: Number(best.visits),
      drop: drop
    };
  }

  function reviewMoveWithReply(preReport, postReport, chosenMove, options) {
    options = options || {};
    var best = childForMove(preReport, preReport && preReport.bestMove);
    var minimum = Number(options.minVisits) || 0;
    var threshold = Number(options.threshold) || 0;
    if (!best || Number(best.visits) < minimum || Number(best.winRate) < 0 || !postReport) return null;
    if (Number(postReport.rootVisits) < minimum || Number(postReport.rootWinRate) < 0 ||
        Number(postReport.rootWinRate) > 10000) return null;
    if (Number(postReport.moveNumber) !== Number(preReport.moveNumber) + 1 ||
        Number(postReport.turn) !== 3 - Number(preReport.turn)) return null;
    var chosenWinRate = 10000 - Number(postReport.rootWinRate);
    var drop = Number(best.winRate) - chosenWinRate;
    if (drop < threshold) return null;
    return {
      report: preReport,
      postReport: postReport,
      chosenMove: Number(chosenMove),
      chosenWinRate: chosenWinRate,
      chosenVisits: Number(postReport.rootVisits),
      bestMove: Number(best.move),
      bestWinRate: Number(best.winRate),
      bestVisits: Number(best.visits),
      drop: drop,
      finished: false
    };
  }

  function reviewFinishedMove(report, chosenMove, snapshot, humanColor, options) {
    options = options || {};
    var best = childForMove(report, report && report.bestMove);
    var minimum = Number(options.minVisits) || 0;
    var threshold = Number(options.threshold) || 0;
    if (!best || Number(best.visits) < minimum || Number(best.winRate) < 0 || !snapshot.over) return null;
    var winner = Number(snapshot.winner);
    if (winner !== 1 && winner !== 2 && winner !== 3) return null;
    var chosenWinRate = winner === Number(humanColor) ? 10000 : winner === 3 ? 5000 : 0;
    var drop = Number(best.winRate) - chosenWinRate;
    if (drop < threshold) return null;
    return {
      report: report,
      postReport: null,
      chosenMove: Number(chosenMove),
      chosenWinRate: chosenWinRate,
      chosenVisits: 0,
      bestMove: Number(best.move),
      bestWinRate: Number(best.winRate),
      bestVisits: Number(best.visits),
      drop: drop,
      finished: true
    };
  }

  function postmortemMistake(report, chosenMove, ply, preSnapshot, options) {
    options = options || {};
    var review = reviewMove(report, chosenMove, {
      minVisits: Number(options.minVisits) || 0,
      threshold: 0
    });
    if (!review) return null;
    return {
      ply: Number(ply) || 0,
      snapshot: preSnapshot || null,
      chosenMove: review.chosenMove,
      chosenWinRate: review.chosenWinRate,
      chosenVisits: review.chosenVisits,
      bestMove: review.bestMove,
      bestWinRate: review.bestWinRate,
      bestVisits: review.bestVisits,
      drop: review.drop
    };
  }

  function rankMistakes(results, threshold, limit) {
    var minimum = Number(threshold) || 0;
    var count = typeof limit === 'number' ? limit : 8;
    return (results || []).filter(function (item) {
      return item && Number(item.drop) >= minimum;
    }).sort(function (a, b) {
      var drop = Number(b.drop) - Number(a.drop);
      if (drop) return drop;
      return Number(a.ply) - Number(b.ply);
    }).slice(0, count);
  }

  function territoryPoint(report, index) {
    if (!report || index < 0 || !report.black || !report.white ||
        index >= report.black.length || index >= report.white.length) return null;
    var samples = Number(report.samples);
    if (!samples || samples < 0) return null;
    var blackCount = Number(report.black[index]);
    var whiteCount = Number(report.white[index]);
    var black = Math.round(100 * blackCount / samples);
    var white = Math.round(100 * whiteCount / samples);
    return {
      black: black,
      white: white,
      neutral: Math.max(0, 100 - black - white),
      owner: blackCount === whiteCount ? 0 : blackCount > whiteCount ? 1 : 2,
      strength: Math.max(blackCount, whiteCount) / samples
    };
  }

  function territorySummary(report) {
    if (!report || !Number(report.samples)) return null;
    var black = 0;
    var white = 0;
    var points = report.black.length;
    for (var point = 0; point < points; point++) {
      black += Number(report.black[point]);
      white += Number(report.white[point]);
    }
    var total = points * Number(report.samples);
    var blackPercent = Math.round(100 * black / total);
    var whitePercent = Math.round(100 * white / total);
    return {
      black: blackPercent,
      white: whitePercent,
      neutral: Math.max(0, 100 - blackPercent - whitePercent),
      samples: Number(report.samples)
    };
  }

  function turnAt(length, initialTurn) {
    var even = Number(length) % 2 === 0;
    if (Number(initialTurn) === 2) return even ? 2 : 1;
    return even ? 1 : 2;
  }

  function countHumanMoves(moves, initialTurn, humanColor) {
    var count = 0;
    for (var i = 0; i < (moves || []).length; i++) {
      if (turnAt(i, initialTurn) === Number(humanColor)) count++;
    }
    return count;
  }

  function isSimpleEye(board, point, color) {
    if (!board || Number(board[point]) !== 0) return false;
    var row = Math.floor(point / 9);
    var col = point % 9;
    var neighbors = [];
    if (row > 0) neighbors.push(point - 9);
    if (row < 8) neighbors.push(point + 9);
    if (col > 0) neighbors.push(point - 1);
    if (col < 8) neighbors.push(point + 1);
    for (var i = 0; i < neighbors.length; i++) {
      if (Number(board[neighbors[i]]) !== Number(color)) return false;
    }
    return neighbors.length > 0;
  }

  function countEyes(board, points, color) {
    var count = 0;
    for (var i = 0; i < (points || []).length; i++) {
      if (isSimpleEye(board, Number(points[i]), color)) count++;
    }
    return count;
  }

  function evaluateScenario(goal, snapshot, startSnapshot, humanMoves) {
    if (!goal || !snapshot || !startSnapshot) return '';
    if (goal.type === 'capture') {
      var playerIndex = Number(goal.player) - 1;
      var gained = Number(snapshot.captures[playerIndex]) -
        Number(startSnapshot.captures[playerIndex]);
      if (gained >= Number(goal.count)) return 'success';
      if (Number(goal.turns) > 0 && Number(humanMoves) >= Number(goal.turns)) return 'failure';
      return snapshot.over ? 'failure' : '';
    }
    if (goal.type === 'survive') {
      var minimum = Number(goal.minLiberties) || 2;
      var alive = true;
      var enoughLiberties = true;
      for (var i = 0; i < goal.points.length; i++) {
        var point = Number(goal.points[i]);
        if (Number(snapshot.board[point]) !== Number(goal.color)) alive = false;
        if (Number(snapshot.liberties[point]) < minimum) enoughLiberties = false;
      }
      if (!alive) return 'failure';
      if (Number(humanMoves) >= Number(goal.turns)) {
        return enoughLiberties ? 'success' : 'failure';
      }
      return snapshot.over ? 'failure' : '';
    }
    if (goal.type === 'eyes') {
      var eyes = countEyes(snapshot.board, goal.points, goal.color);
      if (eyes >= Number(goal.minEyes)) return 'success';
      if (Number(goal.turns) > 0 && Number(humanMoves) >= Number(goal.turns)) return 'failure';
      return snapshot.over ? 'failure' : '';
    }
    if (goal.type === 'win') {
      if (!snapshot.over) return '';
      return Number(snapshot.winner) === Number(goal.color) ? 'success' : 'failure';
    }
    throw new Error('Unknown scenario goal: ' + goal.type);
  }

  function tacticalLiberty(value, hasStone) {
    var count = Number(value);
    return hasStone && (count === 1 || count === 2) ? count : 0;
  }

  function libertyLabel(value) {
    var count = Number(value);
    if (count === 1) return 'one liberty';
    if (count === 2) return 'two liberties';
    return '';
  }

  function formatWinRate(value) {
    var rate = Number(value);
    if (!isFinite(rate) || rate < 0 || rate > 10000) return '';
    return String(Math.round(rate / 100)) + '%';
  }

  return {
    positionKey: positionKey,
    createRequest: createRequest,
    requestIsCurrent: requestIsCurrent,
    reportMatchesSnapshot: reportMatchesSnapshot,
    rankChildren: rankChildren,
    minimumVisits: minimumVisits,
    hintCandidates: hintCandidates,
    coachMinimumVisits: coachMinimumVisits,
    reviewMove: reviewMove,
    reviewMoveWithReply: reviewMoveWithReply,
    reviewFinishedMove: reviewFinishedMove,
    postmortemMistake: postmortemMistake,
    rankMistakes: rankMistakes,
    territoryPoint: territoryPoint,
    territorySummary: territorySummary,
    turnAt: turnAt,
    countHumanMoves: countHumanMoves,
    evaluateScenario: evaluateScenario,
    isSimpleEye: isSimpleEye,
    countEyes: countEyes,
    tacticalLiberty: tacticalLiberty,
    libertyLabel: libertyLabel,
    formatWinRate: formatWinRate
  };
});
