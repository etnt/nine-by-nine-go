//! go9x9 — self-contained 9x9 Go rules engine plus MCTS computer opponent.
//!
//! Pure Rust, no dependencies, compiles to native and wasm32-unknown-unknown
//! (cdylib). JavaScript talks to the Wasm module through the plain C ABI
//! below; no wasm-bindgen glue is required.
//!
//! Colors: 0 empty, 1 black, 2 white. Moves: 0..=80 are points (row-major,
//! top-left origin), 81 = pass. Komi is 6.5 for white (Chinese area scoring).

mod board;
mod game;
mod mcts;
mod rng;
mod zobrist;

use std::sync::Mutex;

use board::MAX_POINTS;
use game::Game;
use rng::Rng;

/// Global game state. Wasm execution is single threaded; native callers
/// (tests) serialize through the mutex as well.
static GAME: Mutex<Option<Game>> = Mutex::new(None);

/// Stable storage for the latest on-demand liberty report.
static LIBERTIES: Mutex<[u8; MAX_POINTS]> = Mutex::new([0; MAX_POINTS]);

#[derive(Clone, Debug)]
struct AnalysisChild {
    mv: i32,
    visits: u32,
    win_rate_x10000: i32,
}

#[derive(Clone, Debug)]
struct Analysis {
    position_hash: u64,
    move_number: u32,
    turn: i32,
    simulations: u32,
    best_move: i32,
    root_visits: u32,
    root_win_rate_x10000: i32,
    children: Vec<AnalysisChild>,
}

/// The latest practice report. Game-state calls invalidate this report.
static ANALYSIS: Mutex<Option<Analysis>> = Mutex::new(None);

/// The latest territory estimate. Game-state calls invalidate this report.
static TERRITORY: Mutex<Option<mcts::TerritoryReport>> = Mutex::new(None);

fn clear_analysis() {
    let mut guard = match ANALYSIS.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = None;
}

fn clear_territory() {
    let mut guard = match TERRITORY.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = None;
}

fn clear_reports() {
    clear_analysis();
    clear_territory();
}

fn set_territory(report: mcts::TerritoryReport) {
    let mut guard = match TERRITORY.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(report);
}

fn with_territory<R>(f: impl FnOnce(&Option<mcts::TerritoryReport>) -> R) -> R {
    let guard = match TERRITORY.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&guard)
}

fn set_analysis(analysis: Analysis) {
    let mut guard = match ANALYSIS.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(analysis);
}

fn with_analysis<R>(f: impl FnOnce(&Option<Analysis>) -> R) -> R {
    let guard = match ANALYSIS.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&guard)
}

fn win_rate_x10000(value_sum: f32, visits: u32) -> i32 {
    if visits == 0 {
        return -1;
    }
    let rate = (value_sum / visits as f32 + 1.0) / 2.0;
    (rate.clamp(0.0, 1.0) * 10000.0).round() as i32
}

fn analysis_from_report(report: mcts::SearchReport) -> Analysis {
    let root_win_rate_x10000 = win_rate_x10000(report.root_value_sum, report.root_visits);
    let children = report
        .children
        .iter()
        .map(|child| AnalysisChild {
            mv: child.mv,
            visits: child.visits,
            win_rate_x10000: win_rate_x10000(child.value_sum, child.visits),
        })
        .collect();
    Analysis {
        position_hash: report.position_hash,
        move_number: report.move_number,
        turn: report.player as i32,
        simulations: report.simulations,
        best_move: report.best_move,
        root_visits: report.root_visits,
        root_win_rate_x10000,
        children,
    }
}

/// Run `f` with the current game, lazily creating a fresh one if needed.
fn with_game<R>(f: impl FnOnce(&mut Game) -> R) -> R {
    let mut guard = match GAME.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.is_none() {
        *guard = Some(Game::new());
    }
    f(guard.as_mut().unwrap())
}

fn current_position_hash() -> u64 {
    with_game(|g| zobrist::hash(&g.board))
}

/// Reset to a fresh 9x9 game.
#[no_mangle]
pub extern "C" fn go_reset(seed: u32) {
    go_reset_size(seed, 9);
}

/// Reset to a fresh game with board size 9 or 13.
/// `seed` is accepted for API symmetry; the game start is deterministic.
#[no_mangle]
pub extern "C" fn go_reset_size(seed: u32, size: i32) {
    clear_reports();
    let _ = seed;
    let size = if size == 13 { 13 } else { 9 };
    let mut guard = match GAME.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(Game::with_size(size));
}

/// Current board side length: 9 or 13.
#[no_mangle]
pub extern "C" fn go_board_size() -> i32 {
    with_game(|g| g.board.side() as i32)
}

/// Play a move: a board point or the current pass value.
/// Returns 1 on success, 0 if illegal, -1 if the game is already over.
#[no_mangle]
pub extern "C" fn go_play(mv: i32) -> i32 {
    clear_reports();
    with_game(|g| g.play(mv))
}

/// Run MCTS for `simulations` iterations using `seed` for its RNG, play the
/// chosen move and return it (0..=80 stone, 81 pass). Returns -1 if the game
/// is already over. The search is positional-superko-aware at the root (it
/// receives the full game history), so the selected move is legal under the
/// Game rules; a safe fallback picks a legal stone move rather than passing
/// silently if the selected move is ever refused. Fully deterministic for
/// identical (state, sims, seed).
#[no_mangle]
pub extern "C" fn go_genmove(simulations: u32, seed: u32) -> i32 {
    clear_reports();
    with_game(|g| {
        if g.over {
            return -1;
        }
        let sims = simulations.max(1);
        let pass = g.board.pass();
        let mv = mcts::search(&g.board, &g.history, sims, &mut Rng::new(seed));
        if mv == pass || g.play(mv) == 1 {
            if mv == pass {
                g.play(pass);
            }
            return mv;
        }
        // Fallback (should not trigger now that the search is superko-aware):
        // never fail silently into a pass while a legal stone move exists.
        for cand in 0..g.board.points() as i32 {
            if g.is_legal(cand) {
                g.play(cand);
                return cand;
            }
        }
        g.play(pass);
        pass
    })
}

/// Pointer to the current board bytes (0/1/2) in linear memory. The first
/// `go_board_size() * go_board_size()` bytes are valid. The storage lives in
/// game state and stays valid until the next game-state call.
#[no_mangle]
pub extern "C" fn go_board_ptr() -> *const u8 {
    with_game(|g| g.board.point.as_ptr())
}

/// Pointer to liberty categories, recomputed without changing game state.
/// Values are 0 empty, 1 one liberty, 2 two liberties, 3 three or more.
/// The first `go_board_size() * go_board_size()` bytes are valid.
#[no_mangle]
pub extern "C" fn go_liberties_ptr() -> *const u8 {
    let report = with_game(|g| g.board.liberty_report());
    let mut guard = match LIBERTIES.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = report;
    guard.as_ptr()
}

/// 1 black to move, 2 white.
#[no_mangle]
pub extern "C" fn go_turn() -> i32 {
    with_game(|g| g.board.to_move as i32)
}

/// Last move played (a board point or the current pass value), or -1 if none yet.
#[no_mangle]
pub extern "C" fn go_last_move() -> i32 {
    with_game(|g| g.board.last_move)
}

/// Number of moves played so far (stones + passes).
#[no_mangle]
pub extern "C" fn go_move_number() -> i32 {
    with_game(|g| g.board.move_number as i32)
}

/// Stones captured BY `player` (1 black, 2 white); 0 for other values.
#[no_mangle]
pub extern "C" fn go_captures(player: i32) -> i32 {
    with_game(|g| {
        if (1..=2).contains(&player) {
            g.board.captures[player as usize] as i32
        } else {
            0
        }
    })
}

/// Consecutive passes so far (two in a row end the game).
#[no_mangle]
pub extern "C" fn go_passes() -> i32 {
    with_game(|g| g.board.passes as i32)
}

/// 1 if the game has ended (two consecutive passes), else 0.
#[no_mangle]
pub extern "C" fn go_game_over() -> i32 {
    with_game(|g| g.over as i32)
}

/// 0 unfinished, 1 black wins, 2 white wins, 3 tie.
#[no_mangle]
pub extern "C" fn go_winner() -> i32 {
    with_game(|g| g.winner)
}

/// Final black-minus-white margin times 2, komi included (always odd with
/// 6.5 komi). 0 while the game is unfinished.
#[no_mangle]
pub extern "C" fn go_margin_x2() -> i32 {
    with_game(|g| g.margin_x2)
}

/// 1 if `mv` (board point or current pass value) is legal right now, else 0.
#[no_mangle]
pub extern "C" fn go_is_legal(mv: i32) -> i32 {
    with_game(|g| g.is_legal(mv) as i32)
}

/// Current board hash, split into two 32-bit values for JavaScript callers.
#[no_mangle]
pub extern "C" fn go_position_hash_lo() -> u32 {
    current_position_hash() as u32
}

#[no_mangle]
pub extern "C" fn go_position_hash_hi() -> u32 {
    (current_position_hash() >> 32) as u32
}

/// Run MCTS without applying a move. Returns 1 with a report, or 0 when the
/// game is over. The report remains available until the next game-state call.
#[no_mangle]
pub extern "C" fn go_analyze(simulations: u32, seed: u32) -> i32 {
    clear_reports();
    let report = with_game(|g| {
        if g.over {
            None
        } else {
            let sims = simulations.max(1);
            Some(mcts::search_report(
                &g.board,
                &g.history,
                sims,
                &mut Rng::new(seed),
            ))
        }
    });
    if let Some(report) = report {
        set_analysis(analysis_from_report(report));
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn go_analysis_position_hash_lo() -> u32 {
    with_analysis(|a| a.as_ref().map_or(0, |report| report.position_hash as u32))
}

#[no_mangle]
pub extern "C" fn go_analysis_position_hash_hi() -> u32 {
    with_analysis(|a| {
        a.as_ref()
            .map_or(0, |report| (report.position_hash >> 32) as u32)
    })
}

#[no_mangle]
pub extern "C" fn go_analysis_move_number() -> i32 {
    with_analysis(|a| a.as_ref().map_or(-1, |report| report.move_number as i32))
}

#[no_mangle]
pub extern "C" fn go_analysis_turn() -> i32 {
    with_analysis(|a| a.as_ref().map_or(-1, |report| report.turn))
}

#[no_mangle]
pub extern "C" fn go_analysis_simulations() -> u32 {
    with_analysis(|a| a.as_ref().map_or(0, |report| report.simulations))
}

#[no_mangle]
pub extern "C" fn go_analysis_best_move() -> i32 {
    with_analysis(|a| a.as_ref().map_or(-1, |report| report.best_move))
}

#[no_mangle]
pub extern "C" fn go_analysis_root_visits() -> u32 {
    with_analysis(|a| a.as_ref().map_or(0, |report| report.root_visits))
}

#[no_mangle]
pub extern "C" fn go_analysis_root_win_rate_x10000() -> i32 {
    with_analysis(|a| a.as_ref().map_or(-1, |report| report.root_win_rate_x10000))
}

#[no_mangle]
pub extern "C" fn go_analysis_child_count() -> i32 {
    with_analysis(|a| a.as_ref().map_or(0, |report| report.children.len() as i32))
}

#[no_mangle]
pub extern "C" fn go_analysis_child_move(index: i32) -> i32 {
    with_analysis(|a| {
        a.as_ref()
            .and_then(|report| {
                if index < 0 {
                    None
                } else {
                    report.children.get(index as usize)
                }
            })
            .map_or(-1, |child| child.mv)
    })
}

#[no_mangle]
pub extern "C" fn go_analysis_child_visits(index: i32) -> u32 {
    with_analysis(|a| {
        a.as_ref()
            .and_then(|report| {
                if index < 0 {
                    None
                } else {
                    report.children.get(index as usize)
                }
            })
            .map_or(0, |child| child.visits)
    })
}

#[no_mangle]
pub extern "C" fn go_analysis_child_win_rate_x10000(index: i32) -> i32 {
    with_analysis(|a| {
        a.as_ref()
            .and_then(|report| {
                if index < 0 {
                    None
                } else {
                    report.children.get(index as usize)
                }
            })
            .map_or(-1, |child| child.win_rate_x10000)
    })
}

/// Estimate point ownership with seeded playouts. Returns 1 with a report,
/// or 0 when the game is over. Does not change the current game.
#[no_mangle]
pub extern "C" fn go_territory(simulations: u32, seed: u32) -> i32 {
    clear_reports();
    let report = with_game(|g| {
        if g.over {
            None
        } else {
            Some(mcts::territory(&g.board, simulations, &mut Rng::new(seed)))
        }
    });
    if let Some(report) = report {
        set_territory(report);
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn go_territory_position_hash_lo() -> u32 {
    with_territory(|report| {
        report
            .as_ref()
            .map_or(0, |value| value.position_hash as u32)
    })
}

#[no_mangle]
pub extern "C" fn go_territory_position_hash_hi() -> u32 {
    with_territory(|report| {
        report
            .as_ref()
            .map_or(0, |value| (value.position_hash >> 32) as u32)
    })
}

#[no_mangle]
pub extern "C" fn go_territory_move_number() -> i32 {
    with_territory(|report| report.as_ref().map_or(-1, |value| value.move_number as i32))
}

#[no_mangle]
pub extern "C" fn go_territory_turn() -> i32 {
    with_territory(|report| report.as_ref().map_or(-1, |value| value.player as i32))
}

#[no_mangle]
pub extern "C" fn go_territory_samples() -> u32 {
    with_territory(|report| report.as_ref().map_or(0, |value| value.simulations))
}

#[no_mangle]
pub extern "C" fn go_territory_black(index: i32) -> u32 {
    with_territory(|report| {
        report
            .as_ref()
            .and_then(|value| {
                if index < 0 {
                    None
                } else {
                    value.black.get(index as usize)
                }
            })
            .copied()
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn go_territory_white(index: i32) -> u32 {
    with_territory(|report| {
        report
            .as_ref()
            .and_then(|value| {
                if index < 0 {
                    None
                } else {
                    value.white.get(index as usize)
                }
            })
            .copied()
            .unwrap_or(0)
    })
}

/// Engine version (semver major*100 + minor*10 + patch).
#[no_mangle]
pub extern "C" fn go_version() -> i32 {
    140
}

#[cfg(test)]
mod tests {
    use super::*;

    // All C-ABI tests live in this single #[test] because they share the
    // global game and cargo runs tests in parallel threads.

    #[test]
    fn c_abi_full_contract() {
        // --- reset & version ---
        go_reset(0);
        assert_eq!(go_version(), 140);
        assert_eq!(go_turn(), 1);
        assert_eq!(go_last_move(), -1);
        assert_eq!(go_move_number(), 0);
        assert_eq!(go_passes(), 0);
        assert_eq!(go_game_over(), 0);
        assert_eq!(go_winner(), 0);
        assert_eq!(go_margin_x2(), 0);

        // --- board pointer: 81 readable bytes, all empty ---
        let ptr = go_board_ptr();
        let board = unsafe { std::slice::from_raw_parts(ptr, 81) };
        assert_eq!(board.len(), 81);
        assert!(board.iter().all(|&b| b == 0));

        // --- legality on the empty board ---
        for mv in 0..81 {
            assert_eq!(go_is_legal(mv), 1, "mv {mv}");
        }
        assert_eq!(go_is_legal(81), 1); // pass
        assert_eq!(go_is_legal(-1), 0);
        assert_eq!(go_is_legal(82), 0);

        // --- captures via the ABI ---
        // B39 W40 B41 Wpass B31 Wpass B49 captures white 40.
        for &m in &[39, 40, 41, 81, 31, 81, 49] {
            assert_eq!(go_play(m), 1, "playing {m}");
        }
        let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 81) };
        assert_eq!(board[40], 0); // captured
        assert_eq!(go_captures(1), 1); // black captured one stone
        assert_eq!(go_captures(2), 0);
        assert_eq!(go_captures(0), 0);
        assert_eq!(go_captures(3), 0);
        assert_eq!(go_move_number(), 7);

        // --- liberty reports update after captures and keep a stable pointer ---
        go_reset(0);
        let liberty_ptr = go_liberties_ptr();
        let liberties = unsafe { std::slice::from_raw_parts(liberty_ptr, 81) };
        assert!(liberties.iter().all(|&value| value == 0));
        for &m in &[39, 40, 41, 81] {
            assert_eq!(go_play(m), 1);
        }
        let liberties = unsafe { std::slice::from_raw_parts(go_liberties_ptr(), 81) };
        assert_eq!(liberties[40], 2);
        for &m in &[31, 81] {
            assert_eq!(go_play(m), 1);
        }
        let liberties = unsafe { std::slice::from_raw_parts(go_liberties_ptr(), 81) };
        assert_eq!(liberties[40], 1);
        assert_eq!(go_play(49), 1);
        let liberties = unsafe { std::slice::from_raw_parts(go_liberties_ptr(), 81) };
        assert_eq!(liberties[40], 0);
        assert_eq!(go_liberties_ptr(), liberty_ptr);
        go_reset(0);
        assert_eq!(go_play(40), 1);
        let liberties = unsafe { std::slice::from_raw_parts(go_liberties_ptr(), 81) };
        assert_eq!(
            liberties[40], 3,
            "four center liberties use the capped value"
        );
        assert_eq!(go_liberties_ptr(), liberty_ptr);

        // --- suicide refused ---
        go_reset(0);
        for &m in &[0, 39, 1, 41, 2, 31, 3, 49] {
            assert_eq!(go_play(m), 1);
        }
        assert_eq!(go_play(40), 0); // black suicide at 40
        assert_eq!(go_is_legal(40), 0);

        // --- ko refused, tenuki lifts the ban ---
        go_reset(0);
        for &m in &[30, 31, 38, 41, 48, 49, 40] {
            assert_eq!(go_play(m), 1);
        }
        assert_eq!(go_play(39), 1); // white captures ko at 40
        assert_eq!(go_captures(2), 1);
        assert_eq!(go_play(40), 0); // immediate recapture illegal
        assert_eq!(go_is_legal(40), 0);
        assert_eq!(go_play(0), 1); // black tenuki
        assert_eq!(go_play(1), 1); // white answers
        assert_eq!(go_play(40), 1); // recapture now legal, new position
        assert_eq!(go_captures(1), 1);

        // --- pass, two-pass end, scoring, winner, margin ---
        go_reset(0);
        for &m in &[0, 81, 10, 81, 40, 81, 81] {
            assert_eq!(go_play(m), 1);
        }
        assert_eq!(go_game_over(), 1);
        assert_eq!(go_passes(), 2);
        assert_eq!(go_winner(), 1);
        assert_eq!(go_margin_x2(), 149); // 2 * (81 - 6.5)
        assert_eq!(go_play(5), -1); // game over: illegal and pass refused
        assert_eq!(go_play(81), -1);
        assert_eq!(go_is_legal(5), 0);
        assert_eq!(go_is_legal(81), 0);

        // White wins on the empty board by komi when black passes everything.
        go_reset(0);
        for &m in &[81, 40, 81, 41, 81, 81] {
            assert_eq!(go_play(m), 1);
        }
        assert_eq!(go_winner(), 2);
        assert_eq!(go_margin_x2(), -175); // 2 * (0 - 81 - 6.5)

        // --- genmove: legal, deterministic, plays a full game ---
        go_reset(0);
        assert_eq!(go_genmove(64, 12345), 3, "normal move selection changed");
        go_reset(0);
        let a = go_genmove(96, 12345);
        assert!((0..=81).contains(&a));
        go_reset(0);
        let b = go_genmove(96, 12345);
        assert_eq!(a, b, "same seed must reproduce the same move");
        go_reset(0);
        let c = go_genmove(96, 999);
        assert!((0..=81).contains(&c));

        // Self-play black vs white until the game ends.
        go_reset(0);
        let mut moves = 0;
        while go_game_over() == 0 && moves < 400 {
            let mv = go_genmove(48, 700 + moves);
            assert!((0..=81).contains(&mv), "genmove returned {mv}");
            assert_eq!(go_last_move(), mv, "genmove must play what it returns");
            if mv != 81 {
                let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 81) };
                assert_eq!(
                    i32::from(board[mv as usize]),
                    go_turn() ^ 3,
                    "stone placed by mover"
                );
            }
            moves += 1;
        }
        assert_eq!(go_game_over(), 1, "self-play must terminate");
        assert!(go_winner() == 1 || go_winner() == 2 || go_winner() == 3);
        let margin = go_margin_x2();
        assert_ne!(margin, 0);
        assert_ne!(margin % 2, 0, "komi 6.5 makes margin_x2 odd");

        // Board bytes stay valid and in range after all of the above.
        let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 81) };
        assert!(board.iter().all(|&b| b <= 2));

        // genmove on a finished game reports game over.
        assert_eq!(go_genmove(16, 1), -1);

        // A single genmove from a fresh game leaves consistent state.
        go_reset(0);
        let mv = go_genmove(32, 2026);
        assert_eq!(go_move_number(), 1);
        assert_eq!(go_last_move(), mv);
        assert_eq!(go_turn(), 2); // white to move after black's genmove

        // --- practice analysis is deterministic and non-mutating ---
        go_reset(7);
        let initial_hash_lo = go_position_hash_lo();
        let initial_hash_hi = go_position_hash_hi();
        assert_eq!(go_analysis_move_number(), -1);
        assert_eq!(go_analyze(64, 12345), 1);
        assert_eq!(go_analysis_move_number(), 0);
        assert_eq!(go_analysis_turn(), 1);
        assert_eq!(go_analysis_simulations(), 64);
        assert_eq!(go_analysis_root_visits(), 64);
        assert_eq!(go_analysis_position_hash_lo(), initial_hash_lo);
        assert_eq!(go_analysis_position_hash_hi(), initial_hash_hi);
        assert_eq!(go_position_hash_lo(), initial_hash_lo);
        assert_eq!(go_position_hash_hi(), initial_hash_hi);
        assert_eq!(go_move_number(), 0);
        assert_eq!(go_turn(), 1);
        assert_eq!(go_last_move(), -1);
        let root_rate = go_analysis_root_win_rate_x10000();
        assert!((0..=10000).contains(&root_rate));
        let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 81) };
        assert!(board.iter().all(|&b| b == 0));

        let child_count = go_analysis_child_count();
        assert!(child_count > 0);
        let mut previous_visits = u32::MAX;
        let mut first_children = Vec::new();
        for index in 0..child_count {
            let child_move = go_analysis_child_move(index);
            assert!((0..=81).contains(&child_move));
            assert_eq!(go_is_legal(child_move), 1);
            let visits = go_analysis_child_visits(index);
            assert!(visits > 0);
            assert!(visits <= previous_visits);
            previous_visits = visits;
            let rate = go_analysis_child_win_rate_x10000(index);
            assert!((0..=10000).contains(&rate));
            first_children.push((child_move, visits, rate));
        }
        assert!(go_is_legal(go_analysis_best_move()) == 1);
        assert_eq!(go_analysis_child_move(-1), -1);
        assert_eq!(go_analysis_child_move(child_count), -1);
        assert_eq!(go_analysis_child_visits(child_count), 0);
        assert_eq!(go_analysis_child_win_rate_x10000(child_count), -1);

        go_reset(7);
        assert_eq!(go_analysis_move_number(), -1);
        assert_eq!(go_analyze(64, 12345), 1);
        assert_eq!(go_analysis_root_win_rate_x10000(), root_rate);
        let mut second_children = Vec::new();
        for index in 0..child_count {
            second_children.push((
                go_analysis_child_move(index),
                go_analysis_child_visits(index),
                go_analysis_child_win_rate_x10000(index),
            ));
        }
        assert_eq!(first_children, second_children);
        assert_eq!(go_play(0), 1);
        assert_eq!(go_analysis_move_number(), -1);

        go_reset(7);
        assert_eq!(go_play(81), 1);
        assert_eq!(go_play(81), 1);
        assert_eq!(go_analyze(64, 12345), 0);
        assert_eq!(go_analysis_move_number(), -1);

        // --- territory estimates are deterministic and non-mutating ---
        go_reset(11);
        let territory_hash_lo = go_position_hash_lo();
        let territory_hash_hi = go_position_hash_hi();
        assert_eq!(go_territory_move_number(), -1);
        assert_eq!(go_territory(16, 99), 1);
        assert_eq!(go_territory_move_number(), 0);
        assert_eq!(go_territory_turn(), 1);
        assert_eq!(go_territory_samples(), 16);
        assert_eq!(go_territory_position_hash_lo(), territory_hash_lo);
        assert_eq!(go_territory_position_hash_hi(), territory_hash_hi);
        assert_eq!(go_move_number(), 0);
        assert_eq!(go_turn(), 1);
        let mut first_counts = Vec::new();
        for point in 0..81 {
            let black = go_territory_black(point);
            let white = go_territory_white(point);
            assert!(black + white <= 16);
            first_counts.push((black, white));
        }
        go_reset(11);
        assert_eq!(go_territory_move_number(), -1);
        assert_eq!(go_territory(16, 99), 1);
        for point in 0..81 {
            assert_eq!(
                first_counts[point as usize],
                (go_territory_black(point), go_territory_white(point))
            );
        }
        assert_eq!(go_play(0), 1);
        assert_eq!(go_territory_move_number(), -1);
        go_reset(11);
        assert_eq!(go_play(81), 1);
        assert_eq!(go_play(81), 1);
        assert_eq!(go_territory(16, 99), 0);

        // The board pointer is stable across resets and moves: the storage
        // lives in a static and is rewritten in place.
        let p1 = go_board_ptr();
        go_reset(0);
        assert_eq!(go_board_ptr(), p1, "pointer must survive reset");
        go_play(40);
        assert_eq!(go_board_ptr(), p1, "pointer must survive a move");
        go_play(81);
        assert_eq!(go_board_ptr(), p1, "pointer must survive a pass");

        // --- 13x13 mode: 169 points, pass 169 ---
        go_reset_size(3, 13);
        assert_eq!(go_board_size(), 13);
        let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 169) };
        assert!(board.iter().all(|&b| b == 0));
        assert_eq!(go_is_legal(168), 1);
        assert_eq!(go_is_legal(169), 1);
        assert_eq!(go_is_legal(170), 0);
        for &m in &[71, 84, 83, 169, 85, 169] {
            assert_eq!(go_play(m), 1, "setup move {m}");
        }
        assert_eq!(go_play(97), 1);
        assert_eq!(go_captures(1), 1);
        let board = unsafe { std::slice::from_raw_parts(go_board_ptr(), 169) };
        assert_eq!(board[84], 0);
        assert_eq!(go_play(169), 1);
        assert_eq!(go_play(169), 1);
        assert_eq!(go_game_over(), 1);
        assert_eq!(go_winner(), 1);
    }
}
