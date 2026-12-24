//! Flat-arena MCTS with PUCT selection, RAVE (AMAF) priors and heuristic-
//! biased random playouts (captures, atari save/escape, self-atari avoidance,
//! locality and 3x3 pattern bonuses). No neural network, no dependencies.
//! All randomness flows through a caller-supplied seeded `Rng`.
//!
//! Superko: the tree is positional-superko-aware. `search` takes the root
//! history (the positional hashes of every position already played in the
//! game, including the root position itself); every node carries its parent
//! index and position hash, and when a node's candidates are gathered, any
//! stone move whose resulting position is in the root history or in the
//! node's ancestor chain is dropped. Passes stay allowed (they never repeat
//! a stone position). Playouts remain an approximation for speed: they check
//! only simple ko, so a playout may in principle cycle a position inside the
//! tree; final legality is enforced by `Game` at the root.

use std::collections::HashSet;

#[cfg(test)]
use crate::board::PASS;
use crate::board::{cheb, margin_x2, Board, MAX_POINTS, NO_NEIGHBOR};
use crate::rng::Rng;
use crate::zobrist;

const CPUCT: f32 = 1.1;
/// RAVE equivalence constant (Silver's formula): beta = rv / (rv + v + K*rv*v).
/// Larger K fades the RAVE prior faster as real visits accumulate.
const RAVE_EQUIV: f32 = 0.1;
/// Playouts stop at most this many moves after the search root position.
const MAX_PLAYOUT_EXTRA: u32 = 130;
/// After this many playout moves, weak candidate moves become passes.
const PLAYOUT_LATE_MOVE: u32 = 70;

struct Node {
    mv: i32,
    /// Parent index in the arena; -1 for the root.
    parent: i32,
    /// Positional (stone configuration) hash of this node's board.
    hash: u64,
    first_child: i32,
    next_sibling: i32,
    visits: u32,
    /// For a child, results from the perspective of the player who made `mv`.
    /// For the root, results from the perspective of the player to move.
    value_sum: f32,
    rave_visits: f32,
    rave_sum: f32,
    /// Normalized clean heuristic prior (sums to 1 over a node's children).
    prior: f32,
    /// Player to move at this node.
    player: u8,
    terminal: bool,
    board: Board,
    /// Remaining unexpanded moves with their normalized prior, sorted
    /// ascending by noise-perturbed ordering key (pop = best-first).
    untried: Vec<(i32, f32)>,
}

/// Heuristic candidates at `b`: (move, noise-perturbed ordering key, clean
/// weight). The deterministic noise only shuffles the expansion order; the
/// child stores the clean weight as its prior.
fn collect_moves(b: &Board, rng: &mut Rng) -> Vec<(i32, f32, f32)> {
    let mut list: Vec<(i32, f32, f32)> = Vec::with_capacity(b.points() + 1);
    for pt in 0..b.points() {
        if b.point[pt] != 0 || b.ko == pt as u8 {
            continue;
        }
        let (p, legal) = b.move_features(pt);
        if legal {
            list.push((pt as i32, p * (0.9 + 0.2 * rng.next_f32()), p));
        }
    }
    list.push((b.pass(), 0.4, 0.4));
    list
}

/// Candidate list for a node: apply the superko filter (root history plus the
/// node's ancestors, which must include the node's own hash), then normalize
/// the surviving clean weights into priors, then sort ascending by the
/// noise-perturbed ordering key so `pop()` yields the best-first candidate.
fn build_untried(
    b: &Board,
    rng: &mut Rng,
    root_history: &HashSet<u64>,
    ancestors: &[u64],
) -> Vec<(i32, f32)> {
    let mut kept: Vec<(i32, f32, f32)> = Vec::new();
    for (mv, noisy, w) in collect_moves(b, rng) {
        if mv == b.pass() {
            kept.push((mv, noisy, w));
            continue;
        }
        let Some((nb, _, _)) = b.try_play(mv as usize) else {
            continue;
        };
        let h = zobrist::hash(&nb);
        if root_history.contains(&h) || ancestors.contains(&h) {
            continue; // positional superko: repeated stone position
        }
        kept.push((mv, noisy, w));
    }
    let total: f32 = kept.iter().map(|c| c.2).sum();
    let total = if total > 0.0 { total } else { 1.0 };
    let mut out: Vec<(i32, f32, f32)> = kept
        .into_iter()
        .map(|(mv, noisy, w)| (mv, w / total, noisy))
        .collect();
    out.sort_by(|a, x| a.2.partial_cmp(&x.2).unwrap());
    out.into_iter().map(|(mv, prior, _)| (mv, prior)).collect()
}

/// Heuristic-biased random playout. Returns the result from Black's perspective
/// and the final board. Simple ko only (see module docs).
fn playout_board(start: &Board, rng: &mut Rng, markers: &mut [u8; MAX_POINTS]) -> (f32, Board) {
    let mut b = *start;
    let extra = if b.size == 13 { 180 } else { MAX_PLAYOUT_EXTRA };
    let limit = start.move_number + extra;
    let mut last = b.last_move;
    let pass = b.pass();
    let late_move = if b.size == 13 { 110 } else { PLAYOUT_LATE_MOVE };
    while b.passes < 2 && b.move_number < limit {
        let me = b.to_move;
        let mut best_pt = -1i32;
        let mut best_score = 0.0f32; // baseline 0 = passing
        for pt in 0..b.points() {
            let neighbors = b.neighbors(pt);
            if b.point[pt] != 0 || b.ko == pt as u8 || b.is_eye_for(pt, me) {
                continue;
            }
            let mut s = rng.next_f32() * 1.2; // exploration noise
            let mut n_empty = 0usize;
            let mut capture = false;
            let mut saved = false;
            let mut self_atari_risk = true;
            for &nb in neighbors.iter() {
                if nb == NO_NEIGHBOR {
                    continue;
                }
                let nb = nb as usize;
                match b.point[nb] {
                    0 => {
                        n_empty += 1;
                        self_atari_risk = false;
                    }
                    c if c == me => {
                        if b.group_libs(nb, 1) == 1 {
                            // atari friendly group: only a capture saves it
                        } else {
                            saved = true;
                            self_atari_risk = false;
                        }
                    }
                    _ => {
                        if b.group_libs(nb, 1) == 1 {
                            capture = true;
                            self_atari_risk = false;
                        }
                    }
                }
            }
            if self_atari_risk {
                continue; // suicide or pure self-atari: skip entirely
            }
            if capture {
                s += 5.0;
            }
            if saved && (n_empty > 0 || capture) {
                s += 3.5; // save an atari group
            }
            // Locality bonus only for real board points; a pass last move
            // is not a coordinate.
            if (0..pass).contains(&last) {
                let d = cheb(pt, last as usize, b.side());
                if d == 1 {
                    s += 1.0;
                } else if d == 2 {
                    s += 0.4;
                }
            }
            if b.pattern3x3(pt, me) {
                s += 0.5;
            }
            if s > best_score {
                best_score = s;
                best_pt = pt as i32;
            }
        }
        // Late in the playout, weak candidates become passes so the game ends.
        let mv = if best_pt >= 0
            && !(b.move_number - start.move_number > late_move && best_score < 1.6)
        {
            best_pt
        } else {
            pass
        };
        if mv == pass {
            b.play_pass();
        } else if let Some((nb, _, _)) = b.try_play(mv as usize) {
            if markers[mv as usize] == 0 {
                markers[mv as usize] = me;
            }
            b = nb;
        } else {
            b.play_pass(); // cannot happen (candidates pre-filtered); stay safe
        }
        last = b.last_move;
    }
    let mx = margin_x2(&b);
    let result = if mx > 0 {
        1.0
    } else if mx < 0 {
        -1.0
    } else {
        0.0
    };
    (result, b)
}

/// Heuristic-biased random playout; returns the result z from black's
/// perspective (+1 / 0 / -1). Fills `markers` with the color that first
/// played each point (for RAVE).
fn playout(start: &Board, rng: &mut Rng, markers: &mut [u8; MAX_POINTS]) -> f32 {
    playout_board(start, rng, markers).0
}

/// Ownership counts from independent seeded playouts. Playouts use simple ko
/// and the same move limit as MCTS, so these counts are estimates.
#[derive(Clone, Debug, PartialEq)]
pub struct TerritoryReport {
    pub position_hash: u64,
    pub move_number: u32,
    pub player: u8,
    pub simulations: u32,
    pub black: [u32; MAX_POINTS],
    pub white: [u32; MAX_POINTS],
}

pub fn territory(root: &Board, simulations: u32, rng: &mut Rng) -> TerritoryReport {
    let simulations = simulations.max(1);
    let mut black = [0u32; MAX_POINTS];
    let mut white = [0u32; MAX_POINTS];
    let points = root.points();
    for _ in 0..simulations {
        let mut markers = [0u8; MAX_POINTS];
        let (_, final_board) = playout_board(root, rng, &mut markers);
        let owner = crate::board::ownership(&final_board);
        for point in 0..points {
            if owner[point] == 1 {
                black[point] += 1;
            } else if owner[point] == 2 {
                white[point] += 1;
            }
        }
    }
    TerritoryReport {
        position_hash: zobrist::hash(root),
        move_number: root.move_number,
        player: root.to_move,
        simulations,
        black,
        white,
    }
}

fn select_child(nodes: &[Node], ni: usize) -> usize {
    let n = &nodes[ni];
    let sqrt_n = (n.visits as f32).sqrt();
    let mut best = n.first_child as usize;
    let mut best_score = f32::NEG_INFINITY;
    let mut ci = n.first_child;
    while ci != -1 {
        let c = &nodes[ci as usize];
        let v = c.visits as f32;
        let q = if c.visits > 0 { c.value_sum / v } else { 0.0 };
        let qr = if c.rave_visits > 0.0 {
            c.rave_sum / c.rave_visits
        } else {
            q
        };
        // Decaying RAVE beta (Silver's equivalence formula): the RAVE prior
        // fades as real visits accumulate, at a rate set by RAVE_EQUIV.
        let denom = c.rave_visits + v + RAVE_EQUIV * c.rave_visits * v;
        let beta = if denom > 0.0 {
            c.rave_visits / denom
        } else {
            0.0
        };
        let u = CPUCT * c.prior * sqrt_n / (1.0 + v);
        let score = (1.0 - beta) * q + beta * qr + u;
        if score > best_score {
            best_score = score;
            best = ci as usize;
        }
        ci = c.next_sibling;
    }
    best
}

/// Root-child statistics, for tests, diagnostics, and practice tools.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct RootChildStat {
    pub mv: i32,
    pub visits: u32,
    pub value_sum: f32,
    pub rave_visits: f32,
    pub rave_sum: f32,
    pub prior: f32,
}

/// A non-mutating view of one root search. Root and child values use the
/// perspective of the player to move at the root.
#[derive(Clone, Debug)]
pub struct SearchReport {
    pub best_move: i32,
    pub position_hash: u64,
    pub move_number: u32,
    pub player: u8,
    pub simulations: u32,
    pub root_visits: u32,
    pub root_value_sum: f32,
    pub children: Vec<RootChildStat>,
}

fn make_report(
    nodes: &[Node],
    best_move: i32,
    children: Vec<RootChildStat>,
    simulations: u32,
) -> SearchReport {
    SearchReport {
        best_move,
        position_hash: nodes[0].hash,
        move_number: nodes[0].board.move_number,
        player: nodes[0].player,
        simulations,
        root_visits: nodes[0].visits,
        root_value_sum: nodes[0].value_sum,
        children,
    }
}

/// Run `simulations` MCTS iterations from `root`; returns the best move
/// (a board point or the current pass value) without applying it. `root_history` must contain the
/// positional hashes of every position already played in the game (including
/// the root position); the search never proposes a root move that would
/// recreate one of them.
pub fn search(root: &Board, root_history: &[u64], simulations: u32, rng: &mut Rng) -> i32 {
    search_report(root, root_history, simulations, rng).best_move
}

/// Like `search` but also returns the root children's statistics.
#[allow(dead_code)]
pub fn search_stats(
    root: &Board,
    root_history: &[u64],
    simulations: u32,
    rng: &mut Rng,
) -> (i32, Vec<RootChildStat>) {
    let report = search_report(root, root_history, simulations, rng);
    (report.best_move, report.children)
}

/// Run a root search and retain statistics for practice analysis. This function
/// does not apply the selected move to the supplied board or game history.
pub fn search_report(
    root: &Board,
    root_history: &[u64],
    simulations: u32,
    rng: &mut Rng,
) -> SearchReport {
    let mut nodes: Vec<Node> = Vec::with_capacity(simulations as usize + 1);
    let root_points = root.points();
    let root_pass = root.pass();
    let root_hash = zobrist::hash(root);
    let mut history: HashSet<u64> = root_history.iter().copied().collect();
    history.insert(root_hash);
    nodes.push(Node {
        mv: -1,
        parent: -1,
        hash: root_hash,
        first_child: -1,
        next_sibling: -1,
        visits: 0,
        value_sum: 0.0,
        rave_visits: 0.0,
        rave_sum: 0.0,
        prior: 0.0,
        player: root.to_move,
        terminal: false,
        board: *root,
        untried: Vec::new(),
    });
    nodes[0].untried = build_untried(root, rng, &history, &[root_hash]);
    if nodes[0].untried.is_empty() {
        return make_report(&nodes, root_pass, Vec::new(), simulations);
    }

    for _ in 0..simulations {
        // AMAF markers are per-simulation: selection/expansion path moves and
        // playout moves alike, wiped before every simulation.
        let mut markers = [0u8; MAX_POINTS];
        let mut path: Vec<u32> = Vec::with_capacity(64);
        path.push(0);
        let mut cur = 0usize;

        // 1. Selection: descend fully expanded, non-terminal nodes.
        while !nodes[cur].terminal && nodes[cur].untried.is_empty() {
            cur = select_child(&nodes, cur);
            let m = nodes[cur].mv;
            if (0..root_points as i32).contains(&m) && markers[m as usize] == 0 {
                markers[m as usize] = 3 - nodes[cur].player; // the mover
            }
            path.push(cur as u32);
        }

        // 2. Expansion: add one untried child.
        if !nodes[cur].terminal {
            let (mv, prior) = nodes[cur].untried.pop().unwrap();
            let parent_player = nodes[cur].player;
            let parent_hash = nodes[cur].hash;
            let parent_parent = nodes[cur].parent;
            if (0..root_points as i32).contains(&mv) && markers[mv as usize] == 0 {
                markers[mv as usize] = parent_player; // the mover
            }
            let nb = if mv == root_pass {
                let mut nb = nodes[cur].board;
                nb.play_pass();
                nb
            } else {
                nodes[cur]
                    .board
                    .try_play(mv as usize)
                    .expect("untried move was validated")
                    .0
            };
            let terminal = nb.passes >= 2;
            let child_hash = zobrist::hash(&nb);
            let child_idx = nodes.len();
            let old_first_child = nodes[cur].first_child;
            nodes[cur].first_child = child_idx as i32;
            nodes.push(Node {
                mv,
                parent: cur as i32,
                hash: child_hash,
                first_child: -1,
                next_sibling: old_first_child,
                visits: 0,
                value_sum: 0.0,
                rave_visits: 0.0,
                rave_sum: 0.0,
                prior,
                player: nb.to_move,
                terminal,
                board: nb,
                untried: Vec::new(),
            });
            if !terminal {
                // Ancestors of the new node's own candidates: every position
                // above it in the tree plus its own position.
                let mut ancestors: Vec<u64> = Vec::new();
                let mut p = parent_parent;
                while p != -1 {
                    ancestors.push(nodes[p as usize].hash);
                    p = nodes[p as usize].parent;
                }
                ancestors.push(parent_hash);
                ancestors.push(child_hash);
                nodes[child_idx].untried =
                    build_untried(&nodes[child_idx].board, rng, &history, &ancestors);
            }
            path.push(child_idx as u32);
            cur = child_idx;
        }

        // 3. Playout (or direct scoring of a terminal node).
        let z = if nodes[cur].terminal {
            let mx = margin_x2(&nodes[cur].board);
            if mx > 0 {
                1.0
            } else if mx < 0 {
                -1.0
            } else {
                0.0
            }
        } else {
            playout(&nodes[cur].board, rng, &mut markers)
        };

        // 4. Backpropagation.
        for &ni in path.iter() {
            let n = &mut nodes[ni as usize];
            n.visits += 1;
            if ni == 0 {
                n.value_sum += if n.player == 1 { z } else { -z };
            } else {
                let mover = 3 - n.player; // player who made n.mv
                n.value_sum += if mover == 1 { z } else { -z };
            }
        }

        // 5. RAVE: credit every AMAF-marked move of each path node. Markers
        // cover the selection/expansion path moves and the playout moves, and
        // only moves from this simulation are credited.
        for &ni in path.iter() {
            let player = nodes[ni as usize].player;
            let rave_delta = if player == 1 { z } else { -z };
            let mut ci = nodes[ni as usize].first_child;
            while ci != -1 {
                let c = ci as usize;
                let m = nodes[c].mv;
                if (0..root_points as i32).contains(&m) && markers[m as usize] == player {
                    nodes[c].rave_visits += 1.0;
                    nodes[c].rave_sum += rave_delta;
                }
                ci = nodes[c].next_sibling;
            }
        }
    }

    // Pick the most-visited root child; ties break on value, then on the
    // clean prior (children are linked newest-first, so without the prior
    // tie-break the last-expanded = lowest-prior = pass move would win
    // every exact tie).
    let mut best = nodes[0].first_child;
    if best == -1 {
        return make_report(&nodes, root_pass, Vec::new(), simulations);
    }
    let mut ci = nodes[0].first_child;
    while ci != -1 {
        let a = &nodes[ci as usize];
        let b = &nodes[best as usize];
        if a.visits > b.visits
            || (a.visits == b.visits && a.value_sum > b.value_sum)
            || (a.visits == b.visits && a.value_sum == b.value_sum && a.prior > b.prior)
        {
            best = ci;
        }
        ci = a.next_sibling;
    }
    let mut stats = Vec::new();
    let mut ci = nodes[0].first_child;
    while ci != -1 {
        let c = &nodes[ci as usize];
        stats.push(RootChildStat {
            mv: c.mv,
            visits: c.visits,
            value_sum: c.value_sum,
            rave_visits: c.rave_visits,
            rave_sum: c.rave_sum,
            prior: c.prior,
        });
        ci = c.next_sibling;
    }
    let best_move = nodes[best as usize].mv;
    stats.sort_by(|a, b| {
        b.visits
            .cmp(&a.visits)
            .then_with(|| b.value_sum.total_cmp(&a.value_sum))
            .then_with(|| a.mv.cmp(&b.mv))
    });
    make_report(&nodes, best_move, stats, simulations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn search_returns_legal_move_and_is_deterministic() {
        let board = Board::new();
        let history = vec![zobrist::hash(&board)];
        let m1 = search(&board, &history, 64, &mut Rng::new(42));
        let m2 = search(&board, &history, 64, &mut Rng::new(42));
        assert!((0..=81).contains(&m1));
        assert_eq!(m1, m2);

        // From a nearly won position (white 40 has one liberty at 49) the
        // engine must pick a legal move; with enough simulations the winning
        // capture at 49 should dominate the visits.
        let mut bb = Board::new();
        for &m in &[39, 40, 41, PASS, 31, PASS] {
            if m == PASS {
                bb.play_pass();
            } else {
                bb = bb.try_play(m as usize).unwrap().0;
            }
        }
        assert_eq!(bb.point[40], 2);
        let mv = search(&bb, &[zobrist::hash(&bb)], 256, &mut Rng::new(7));
        assert!(mv == PASS || bb.move_features(mv as usize).1);
    }

    #[test]
    fn territory_is_deterministic_and_bounded() {
        let board = Board::new();
        let first = territory(&board, 32, &mut Rng::new(73));
        let second = territory(&board, 32, &mut Rng::new(73));
        assert_eq!(first, second);
        assert_eq!(first.simulations, 32);
        for point in 0..81 {
            assert!(first.black[point] + first.white[point] <= 32);
        }
    }

    #[test]
    fn territory_matches_a_full_black_board() {
        let mut board = Board::new();
        board.point.fill(1);
        let report = territory(&board, 8, &mut Rng::new(19));
        assert!(report.black[..board.points()]
            .iter()
            .all(|&count| count == 8));
        assert!(report.white[..board.points()]
            .iter()
            .all(|&count| count == 0));
    }

    #[test]
    fn playout_board_result_matches_final_score() {
        let board = Board::new();
        let mut markers = [0u8; MAX_POINTS];
        let (result, final_board) = playout_board(&board, &mut Rng::new(5), &mut markers);
        let margin = margin_x2(&final_board);
        let expected = if margin > 0 {
            1.0
        } else if margin < 0 {
            -1.0
        } else {
            0.0
        };
        assert_eq!(result, expected);
    }

    #[test]
    fn playout_terminates_and_scores() {
        let board = Board::new();
        let mut rng = Rng::new(5);
        let mut markers = [0u8; MAX_POINTS];
        let z = playout(&board, &mut rng, &mut markers);
        assert!((-1.0..=1.0).contains(&z));
    }

    #[test]
    fn priors_normalized_positive_and_noise_not_stored() {
        // Empty board: every point is legal with weight 1.0, pass weighs 0.4,
        // so the normalized priors must sum to 1 and the pass prior must be
        // the clean 0.4 / 81.4, not a noise-perturbed value.
        let board = Board::new();
        let h = zobrist::hash(&board);
        let mut rng = Rng::new(3);
        let untried = build_untried(&board, &mut rng, &HashSet::from([h]), &[h]);
        assert_eq!(untried.len(), 82);
        let total: f32 = untried.iter().map(|(_, p)| *p).sum();
        assert!((total - 1.0).abs() < 1e-4, "priors sum to {total}");
        for (_, p) in &untried {
            assert!(*p > 0.0 && *p <= 1.0, "prior {p} out of range");
        }
        let pass_prior = untried.iter().find(|(m, _)| *m == PASS).unwrap().1;
        assert!((pass_prior - 0.4 / 81.4).abs() < 1e-4);
        // Every stone move has the same clean weight on the empty board.
        for (m, p) in &untried {
            if *m != PASS {
                assert!((p - 1.0 / 81.4).abs() < 1e-4, "mv {m} prior {p}");
            }
        }
    }

    #[test]
    fn superko_filter_drops_repeats_but_keeps_pass() {
        // A board with one empty point 0 surrounded so that black's stone
        // there would be... build a simpler check: a board with a single
        // black stone; a white move recreating a historical position is
        // filtered while pass survives.
        let mut b = Board::new();
        b.point[40] = 1;
        b.to_move = 2;
        let h = zobrist::hash(&b);
        // Position after white plays 0: black stone + white stone at 0.
        let (nb, _, _) = b.try_play(0).unwrap();
        let h0 = zobrist::hash(&nb);
        let history: HashSet<u64> = [h, h0].into_iter().collect();
        let mut rng = Rng::new(1);
        let untried = build_untried(&b, &mut rng, &history, &[h]);
        assert!(
            !untried.iter().any(|(m, _)| *m == 0),
            "repeat must be filtered"
        );
        assert!(untried.iter().any(|(m, _)| *m == PASS), "pass must survive");
    }

    #[test]
    fn puct_uses_prior_when_q_equal() {
        let blank = || Node {
            mv: -1,
            parent: -1,
            hash: 0,
            first_child: -1,
            next_sibling: -1,
            visits: 0,
            value_sum: 0.0,
            rave_visits: 0.0,
            rave_sum: 0.0,
            prior: 0.0,
            player: 1,
            terminal: false,
            board: Board::new(),
            untried: Vec::new(),
        };
        let mut nodes = vec![blank(), blank(), blank()];
        nodes[0].visits = 1; // sqrt_n = 1 so the PUCT term is active
        nodes[0].first_child = 1;
        nodes[1].mv = 0;
        nodes[1].prior = 0.1;
        nodes[1].next_sibling = 2;
        nodes[2].mv = 1;
        nodes[2].prior = 0.9;
        // Equal visits and values: the higher prior must win selection.
        assert_eq!(select_child(&nodes, 0), 2);
    }

    #[test]
    fn rave_amaf_credits_path_moves() {
        // Board with three empty corner points (0, 1, 9), all else black,
        // black to move. White has no legal reply anywhere (any white stone
        // there is suicide), so playouts can never free or refill an expanded
        // point: the expanded child's RAVE credit can only come from the
        // path marker set during expansion.
        let mut b = Board::new();
        for i in 0..81usize {
            if i == 0 || i == 1 || i == 9 {
                continue;
            }
            b.point[i] = 1;
        }
        let h = zobrist::hash(&b);
        let (mv, stats) = search_stats(&b, &[h], 1, &mut Rng::new(9));
        assert_eq!(stats.len(), 1);
        assert_ne!(stats[0].mv, PASS);
        assert_eq!(stats[0].mv, mv);
        assert_eq!(stats[0].visits, 1);
        assert_eq!(stats[0].rave_visits, 1.0, "path move must earn AMAF credit");
        assert!(stats[0].rave_sum.abs() <= 1.0);
        // Priors: points 1 and 9 weigh 3.0 (atari-save), point 0 weighs 1.0,
        // pass weighs 0.4; total 7.4.
        assert!((stats[0].prior - 3.0 / 7.4).abs() < 1e-4);
    }

    #[test]
    fn rave_stats_stay_bounded_per_simulation() {
        let board = Board::new();
        let h = zobrist::hash(&board);
        let (_, stats) = search_stats(&board, &[h], 32, &mut Rng::new(17));
        for s in &stats {
            assert!(
                s.rave_visits <= 32.0 + 1e-6,
                "child {:?} rave {}",
                s.mv,
                s.rave_visits
            );
            assert!(s.rave_sum.abs() <= s.rave_visits + 1e-6);
            assert!(s.prior > 0.0);
        }
    }

    #[test]
    fn root_moves_are_superko_legal() {
        // A reached game state where point 17 is legal under simple ko (the
        // ko ban points elsewhere) but would recreate a historical position:
        // positional superko refuses it. The search must never propose 17 as
        // a root move and every expanded root child must be legal under Game.
        let mut g = Game::new();
        for &m in &[
            70, 64, 44, 77, 42, 59, 4, 81, 71, 40, 9, 29, 76, 41, 18, 73, 24, 7, 60, 28, 31, 22,
            69, 27, 72, 56, 58, 32, 39, 16, 10, 67, 21, 26, 14, 57, 30, 79, 8, 80,
        ] {
            assert_eq!(g.play(m), 1);
        }
        // Sanity: 17 is a stone move, simple ko does not ban it, but the
        // Game rules (superko) do.
        assert_eq!(g.board.point[17], 0);
        assert_ne!(g.board.ko, 17);
        assert!(!g.is_legal(17));
        let (mv, stats) = search_stats(&g.board, &g.history, 96, &mut Rng::new(11));
        assert!(
            !stats.iter().any(|s| s.mv == 17),
            "superko repeat at 17 must not be a root candidate"
        );
        for s in &stats {
            if s.mv != PASS {
                assert!(g.is_legal(s.mv), "root child {} illegal", s.mv);
            }
        }
        if mv != PASS {
            assert!(g.is_legal(mv), "selected root move {mv} illegal");
            assert_eq!(g.play(mv), 1);
        }
    }

    #[test]
    fn root_report_uses_side_to_move_perspective() {
        for player in 1..=2 {
            let mut board = Board::new();
            board.point.fill(1);
            board.to_move = player;
            board.passes = 1;
            let history = vec![zobrist::hash(&board)];
            let simulations = 8;
            let report = search_report(&board, &history, simulations, &mut Rng::new(91));
            let expected = if player == 1 { 1.0 } else { -1.0 };
            assert_eq!(report.player, player);
            assert_eq!(report.root_visits, simulations);
            assert_eq!(report.root_value_sum, expected * simulations as f32);
            assert_eq!(report.best_move, PASS);
            assert_eq!(report.children.len(), 1);
            assert_eq!(report.children[0].value_sum, expected * simulations as f32);
        }
    }

    #[test]
    fn search_with_exhausted_root_returns_pass() {
        // A full board: no stone moves at all, only pass survives.
        let mut b = Board::new();
        for i in 0..81usize {
            b.point[i] = 1;
        }
        let h = zobrist::hash(&b);
        let mut rng = Rng::new(2);
        let mv = search(&b, &[h], 8, &mut rng);
        assert_eq!(mv, PASS);
    }
}
