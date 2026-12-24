//! Game wrapper: move validation incl. positional superko, move history,
//! captures-by-player, two-pass game end, Chinese area scoring with 6.5 komi.

#[cfg(test)]
use crate::board::PASS;
use crate::board::{margin_x2, Board};
use crate::zobrist;

pub struct Game {
    pub board: Board,
    /// Hashes of every position that has occurred (starts with the empty board).
    pub history: Vec<u64>,
    pub over: bool,
    /// 0 unfinished, 1 black, 2 white, 3 tie.
    pub winner: i32,
    /// Final black-minus-white margin times 2 (komi included); 0 while unfinished.
    pub margin_x2: i32,
}

impl Game {
    pub fn new() -> Game {
        Game::with_size(9)
    }

    pub fn with_size(size: u8) -> Game {
        let board = Board::with_size(size);
        let history = vec![zobrist::hash(&board)];
        Game {
            board,
            history,
            over: false,
            winner: 0,
            margin_x2: 0,
        }
    }

    fn finish(&mut self) {
        self.over = true;
        self.margin_x2 = margin_x2(&self.board);
        self.winner = if self.margin_x2 > 0 {
            1
        } else if self.margin_x2 < 0 {
            2
        } else {
            3
        };
    }

    /// Try a stone move exactly once: returns the resulting board if `mv` is
    /// legal under occupancy, ko and suicide AND positional superko (the
    /// position after the move must never have occurred before).
    fn try_superko(&self, mv: usize) -> Option<Board> {
        let (nb, _, _) = self.board.try_play(mv)?;
        let h = zobrist::hash(&nb);
        if self.history.contains(&h) {
            None
        } else {
            Some(nb)
        }
    }

    /// Play a stone point or the pass value for the current board size.
    /// Returns 1 ok, 0 illegal, -1 game over.
    pub fn play(&mut self, mv: i32) -> i32 {
        if self.over {
            return -1;
        }
        if mv == self.board.pass() {
            self.board.play_pass();
            if self.board.passes >= 2 {
                self.finish();
            }
            return 1;
        }
        if mv < 0 || mv >= self.board.points() as i32 {
            return 0;
        }
        let mv = mv as usize;
        match self.try_superko(mv) {
            Some(nb) => {
                self.board = nb;
                self.history.push(zobrist::hash(&nb));
                1
            }
            None => 0,
        }
    }

    /// Legality of `mv` without applying it.
    pub fn is_legal(&self, mv: i32) -> bool {
        if self.over {
            return false;
        }
        if mv == self.board.pass() {
            return true;
        }
        // try_play already covers occupancy, ko and suicide; no cheap
        // pre-check and no second application needed.
        mv >= 0 && mv < self.board.points() as i32 && self.try_superko(mv as usize).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::NEIGH;

    /// Ko position after the setup sequence in board.rs tests:
    /// black 30,38,48,40 / white 31,41,49, white to move captures at 39.
    fn ko_game() -> Game {
        let mut g = Game::new();
        for &m in &[30, 31, 38, 41, 48, 49, 40] {
            assert_eq!(g.play(m), 1);
        }
        assert_eq!(g.play(39), 1); // white captures the ko stone at 40
        assert_eq!(g.board.captures[2], 1);
        assert_eq!(g.board.ko, 40);
        g
    }

    #[test]
    fn immediate_ko_recapture_illegal() {
        let mut g = ko_game();
        // Black to move; simple ko and superko both forbid the recapture.
        assert_eq!(g.play(40), 0);
        // Any other black move is fine.
        assert_eq!(g.play(0), 1);
    }

    #[test]
    fn simple_ko_ban_lifted_but_superko_still_bans() {
        let mut g = ko_game();
        // After white captured at 39, black's recapture at 40 would recreate
        // the position before the capture (it is in the history). Clear the
        // simple-ko ban by hand: simple ko would now ALLOW the recapture,
        // positional superko must still reject it.
        assert_eq!(g.play(40), 0); // banned while simple ko is active
        g.board.ko = 81; // pretend the ko ban expired
        assert_eq!(g.play(40), 0); // superko still rejects the repetition
    }

    #[test]
    fn superko_allows_recapture_when_position_is_new() {
        let mut g = ko_game();
        // Black plays a stone elsewhere, white answers elsewhere: the board
        // now differs from every stored position, so the ko recapture at 40
        // creates a NEW position and must be legal.
        assert_eq!(g.play(0), 1); // black tenuki
        assert_eq!(g.play(1), 1); // white answers
        assert_eq!(g.play(40), 1); // black recaptures the ko
        assert_eq!(g.board.point[39], 0);
        assert_eq!(g.board.captures[1], 1);
    }

    #[test]
    fn two_passes_end_game_and_score() {
        // Black owns the board; white passes everything.
        let mut g = Game::new();
        for &m in &[0, PASS, 10, PASS, 40, PASS, PASS] {
            assert_eq!(g.play(m), 1);
        }
        assert!(g.over);
        assert_eq!(g.winner, 1);
        assert_eq!(g.margin_x2, 149);
        // Move 81 is refused once the game is over.
        assert_eq!(g.play(81), -1);
        assert_eq!(g.play(0), -1);
    }

    #[test]
    fn white_wins_by_komi_with_zero_stones() {
        let mut g = Game::new();
        for &m in &[PASS, 40, PASS, 41, PASS, PASS] {
            assert_eq!(g.play(m), 1);
        }
        assert!(g.over);
        assert_eq!(g.winner, 2);
        assert_eq!(g.margin_x2, -175);
    }

    #[test]
    fn is_legal_matches_play() {
        let mut g = ko_game();
        assert!(!g.is_legal(40));
        assert!(g.is_legal(0));
        assert!(g.is_legal(81));
        assert!(!g.is_legal(-1));
        assert!(!g.is_legal(82));
        assert_eq!(g.play(40), 0);
        assert_eq!(g.play(0), 1);
        assert!(!g.over);
        let _ = NEIGH; // keep import used if NEIGH checks are added later
    }

    #[test]
    fn move_number_and_last_move_tracking() {
        let mut g = Game::new();
        assert_eq!(g.board.last_move, -1);
        assert_eq!(g.board.move_number, 0);
        g.play(40);
        g.play(81);
        assert_eq!(g.board.move_number, 2);
        assert_eq!(g.board.last_move, 81);
        g.play(41);
        assert_eq!(g.board.last_move, 41);
    }
}
