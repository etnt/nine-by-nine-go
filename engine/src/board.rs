//! Go board for 9x9 and 13x13: stones, liberties, captures, suicide, simple
//! ko, passes, Chinese area scoring. Colors: 0 = empty, 1 = black, 2 = white.
//! Moves are row-major board points; the point after the board is pass.

pub const MAX_SIZE: usize = 13;
pub const MAX_POINTS: usize = MAX_SIZE * MAX_SIZE;
pub const NO_NEIGHBOR: u8 = u8::MAX;
/// Default 9x9 pass value, kept for tests and callers that use the old size.
#[allow(dead_code)]
pub const PASS: i32 = 81;
pub const KOMI: f32 = 6.5;

const fn build_neighbors(size: usize) -> [[u8; 4]; MAX_POINTS] {
    #![allow(unused_assignments)]
    let mut t = [[NO_NEIGHBOR; 4]; MAX_POINTS];
    let mut i = 0;
    while i < size * size {
        let r = i / size;
        let c = i % size;
        let mut k = 0usize;
        if r > 0 {
            t[i][k] = (i - size) as u8;
            k += 1;
        }
        if r < size - 1 {
            t[i][k] = (i + size) as u8;
            k += 1;
        }
        if c > 0 {
            t[i][k] = (i - 1) as u8;
            k += 1;
        }
        if c < size - 1 {
            t[i][k] = (i + 1) as u8;
            k += 1;
        }
        i += 1;
    }
    t
}

pub static NEIGH9: [[u8; 4]; MAX_POINTS] = build_neighbors(9);
pub static NEIGH13: [[u8; 4]; MAX_POINTS] = build_neighbors(13);
#[allow(dead_code)]
pub static NEIGH: [[u8; 4]; MAX_POINTS] = build_neighbors(9);

/// Chebyshev distance between two points on a board of `size`.
pub fn cheb(a: usize, b: usize, size: usize) -> i32 {
    let (ra, ca) = (a / size, a % size);
    let (rb, cb) = (b / size, b % size);
    (ra as i32 - rb as i32)
        .abs()
        .max((ca as i32 - cb as i32).abs())
}

/// Board state. Cheap to copy, so MCTS/playouts clone freely.
#[derive(Clone, Copy)]
pub struct Board {
    pub size: u8,
    pub point: [u8; MAX_POINTS],
    pub to_move: u8,
    /// Simple-ko point forbidden for the immediate recapture; equals pass if none.
    pub ko: u8,
    /// Stones captured BY each player (index 1 = black, 2 = white).
    pub captures: [u32; 3],
    pub passes: u32,
    pub last_move: i32,
    pub move_number: u32,
}

impl Board {
    #[allow(dead_code)]
    pub fn new() -> Board {
        Board::with_size(9)
    }

    pub fn with_size(size: u8) -> Board {
        let size = if size == 13 { 13 } else { 9 };
        Board {
            size,
            point: [0; MAX_POINTS],
            to_move: 1,
            ko: (size as usize * size as usize) as u8,
            captures: [0; 3],
            passes: 0,
            last_move: -1,
            move_number: 0,
        }
    }

    pub fn side(&self) -> usize {
        self.size as usize
    }

    pub fn points(&self) -> usize {
        self.side() * self.side()
    }

    pub fn pass(&self) -> i32 {
        self.points() as i32
    }

    pub fn neighbors(&self, pt: usize) -> &'static [u8; 4] {
        if self.size == 13 {
            &NEIGH13[pt]
        } else {
            &NEIGH9[pt]
        }
    }

    pub fn play_pass(&mut self) {
        self.passes += 1;
        self.ko = self.pass() as u8;
        self.last_move = self.pass();
        self.move_number += 1;
        self.to_move = 3 - self.to_move;
    }

    /// Liberties of the group containing `start`, capped: exact count when
    /// <= cap, otherwise cap + 1. Early exit keeps this fast.
    pub fn group_libs(&self, start: usize, cap: usize) -> usize {
        let color = self.point[start];
        if color == 0 {
            return 0;
        }
        let mut stack = [0u8; MAX_POINTS];
        let mut sp = 0usize;
        let mut seen = [false; MAX_POINTS];
        let mut is_lib = [false; MAX_POINTS];
        let mut count = 0usize;
        stack[sp] = start as u8;
        sp += 1;
        seen[start] = true;
        while sp > 0 {
            sp -= 1;
            let p = stack[sp] as usize;
            for &n in self.neighbors(p).iter() {
                if n == NO_NEIGHBOR {
                    continue;
                }
                let n = n as usize;
                if self.point[n] == 0 {
                    if !is_lib[n] {
                        is_lib[n] = true;
                        count += 1;
                        if count > cap {
                            return cap + 1;
                        }
                    }
                } else if self.point[n] == color && !seen[n] {
                    seen[n] = true;
                    stack[sp] = n as u8;
                    sp += 1;
                }
            }
        }
        count
    }

    /// Liberty category for every point: 0 empty, 1 one liberty, 2 two
    /// liberties, 3 three or more. Legal groups always have a liberty.
    pub fn liberty_report(&self) -> [u8; MAX_POINTS] {
        let mut report = [0u8; MAX_POINTS];
        let mut visited = [false; MAX_POINTS];
        let points = self.points();
        for start in 0..points {
            if self.point[start] == 0 || visited[start] {
                continue;
            }
            let color = self.point[start];
            let mut stack = [0u8; MAX_POINTS];
            let mut stack_len = 1;
            let mut group = [0u8; MAX_POINTS];
            let mut group_len = 0;
            let mut liberty_seen = [false; MAX_POINTS];
            let mut liberties = 0usize;
            stack[0] = start as u8;
            visited[start] = true;

            while stack_len > 0 {
                stack_len -= 1;
                let point = stack[stack_len] as usize;
                group[group_len] = point as u8;
                group_len += 1;
                for &neighbor in self.neighbors(point).iter() {
                    if neighbor == NO_NEIGHBOR {
                        continue;
                    }
                    let neighbor = neighbor as usize;
                    if self.point[neighbor] == 0 {
                        if !liberty_seen[neighbor] {
                            liberty_seen[neighbor] = true;
                            liberties += 1;
                        }
                    } else if self.point[neighbor] == color && !visited[neighbor] {
                        visited[neighbor] = true;
                        stack[stack_len] = neighbor as u8;
                        stack_len += 1;
                    }
                }
            }

            let value = if liberties >= 3 { 3 } else { liberties as u8 };
            for &point in group[..group_len].iter() {
                report[point as usize] = value;
            }
        }
        report
    }

    fn remove_group(&mut self, start: usize, color: u8, single_pt: &mut u8) -> usize {
        let mut stack = [0u8; MAX_POINTS];
        let mut sp = 0usize;
        let mut seen = [false; MAX_POINTS];
        let mut count = 0usize;
        stack[sp] = start as u8;
        sp += 1;
        seen[start] = true;
        while sp > 0 {
            sp -= 1;
            let p = stack[sp] as usize;
            self.point[p] = 0;
            count += 1;
            for &n in self.neighbors(p).iter() {
                if n == NO_NEIGHBOR {
                    continue;
                }
                let n = n as usize;
                if self.point[n] == color && !seen[n] {
                    seen[n] = true;
                    stack[sp] = n as u8;
                    sp += 1;
                }
            }
        }
        if count == 1 {
            *single_pt = start as u8;
        }
        count
    }

    /// Cheap 3x3 neighborhood shape test: own presence plus enemy contact
    /// around an empty point (used for heuristic move weighting).
    pub fn pattern3x3(&self, pt: usize, me: u8) -> bool {
        let side = self.side();
        let (r, c) = (pt / side, pt % side);
        let mut own = 0;
        let mut enemy = 0;
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let rr = r as i32 + dr;
                let cc = c as i32 + dc;
                if rr < 0 || cc < 0 || rr >= side as i32 || cc >= side as i32 {
                    continue;
                }
                match self.point[(rr as usize * side + cc as usize) as usize] {
                    0 => {}
                    x if x == me => own += 1,
                    _ => enemy += 1,
                }
            }
        }
        own >= 2 && enemy >= 1
    }

    /// Heuristic weight (prior) of playing at empty `pt`, plus whether the
    /// move is legal (not suicide). Single source of truth for both MCTS
    /// expansion order and playout move choice.
    pub fn move_features(&self, pt: usize) -> (f32, bool) {
        let me = self.to_move;
        let mut n_empty = 0usize;
        let mut capture = false;
        let mut saved = false;
        for &nb in self.neighbors(pt).iter() {
            if nb == NO_NEIGHBOR {
                continue;
            }
            let nb = nb as usize;
            let c = self.point[nb];
            if c == 0 {
                n_empty += 1;
            } else if c == 3 - me {
                if self.group_libs(nb, 1) == 1 {
                    capture = true; // enemy group whose last liberty is pt
                }
            } else if self.group_libs(nb, 1) > 1 {
                saved = true; // merging keeps >= 1 liberty
            }
        }
        let legal = capture || n_empty > 0 || saved;
        if !legal {
            return (0.0, false);
        }
        let mut p = 1.0f32;
        if capture {
            p += 3.0;
        }
        if saved && (n_empty > 0 || capture) {
            p += 2.0; // escaping (or capturing out of) atari
        }
        if n_empty == 0 && !capture {
            p -= 0.6; // contact play, often self-atari
        }
        // Locality bonus only for real board points; a pass is not a coordinate.
        if self.last_move >= 0 && self.last_move < self.pass() {
            let d = cheb(pt, self.last_move as usize, self.side());
            if d == 1 {
                p += 0.8;
            } else if d == 2 {
                p += 0.3;
            }
        }
        if self.pattern3x3(pt, me) {
            p += 0.4;
        }
        (p.max(0.05), true)
    }

    /// Apply a stone move. Returns the new board plus (captured count,
    /// captured point if exactly one stone was captured, else the pass value).
    /// Returns None if the move is illegal (occupied, ko, or suicide).
    pub fn try_play(&self, mv: usize) -> Option<(Board, u8, u8)> {
        let pass = self.pass();
        if mv >= self.points() || self.point[mv] != 0 || self.ko == mv as u8 {
            return None;
        }
        let mut b = *self;
        let me = b.to_move;
        let opp = 3 - me;
        b.point[mv] = me;
        let mut cap = 0u8;
        let mut cap_pt: u8 = pass as u8;
        for &n in self.neighbors(mv).iter() {
            if n == NO_NEIGHBOR {
                continue;
            }
            let n = n as usize;
            if b.point[n] == opp && b.group_libs(n, 0) == 0 {
                cap = (cap as usize + b.remove_group(n, opp, &mut cap_pt)) as u8;
            }
        }
        // Suicide check (after captures).
        if b.group_libs(mv, 0) == 0 {
            return None;
        }
        // Simple ko: single stone that captured exactly one stone and now has
        // exactly one liberty.
        let mut single = true;
        let mut own_libs = 0usize;
        for &n in b.neighbors(mv).iter() {
            if n == NO_NEIGHBOR {
                continue;
            }
            let n = n as usize;
            if b.point[n] == me {
                single = false;
            } else if b.point[n] == 0 {
                own_libs += 1;
            }
        }
        b.ko = if cap == 1 && single && own_libs == 1 {
            cap_pt
        } else {
            pass as u8
        };
        b.to_move = opp;
        b.passes = 0;
        b.last_move = mv as i32;
        b.move_number += 1;
        b.captures[me as usize] += cap as u32;
        Some((b, cap, cap_pt))
    }

    /// True if `pt` is a one-point eye for `color` (playouts must not fill
    /// their own eyes, otherwise games never settle).
    pub fn is_eye_for(&self, pt: usize, color: u8) -> bool {
        for &n in self.neighbors(pt).iter() {
            if n != NO_NEIGHBOR && self.point[n as usize] != color {
                return false;
            }
        }
        let side = self.side();
        let (r, c) = (pt / side, pt % side);
        let mut bad = 0;
        let mut total = 0;
        for &(dr, dc) in [(-1i32, -1i32), (-1, 1), (1, -1), (1, 1)].iter() {
            let rr = r as i32 + dr;
            let cc = c as i32 + dc;
            if rr < 0 || cc < 0 || rr >= side as i32 || cc >= side as i32 {
                continue;
            }
            total += 1;
            if self.point[(rr as usize * side + cc as usize) as usize] == 3 - color {
                bad += 1;
            }
        }
        if total == 4 {
            bad <= 1
        } else {
            bad == 0
        }
    }
}

/// Owner of every point: 0 neutral, 1 Black, 2 White. Stones belong to their
/// color. An empty region belongs to its only bordering color, or to nobody.
pub fn ownership(b: &Board) -> [u8; MAX_POINTS] {
    let mut owner = [0u8; MAX_POINTS];
    let points = b.points();
    for point in 0..points {
        if b.point[point] != 0 {
            owner[point] = b.point[point];
        }
    }

    let mut seen = [false; MAX_POINTS];
    let mut stack = [0u8; MAX_POINTS];
    for start in 0..points {
        if b.point[start] != 0 || seen[start] {
            continue;
        }
        let mut region = [0u8; MAX_POINTS];
        let mut region_len = 0usize;
        let mut sp = 1usize;
        let mut touch_b = false;
        let mut touch_w = false;
        stack[0] = start as u8;
        seen[start] = true;
        while sp > 0 {
            sp -= 1;
            let point = stack[sp] as usize;
            region[region_len] = point as u8;
            region_len += 1;
            for &neighbor in b.neighbors(point).iter() {
                if neighbor == NO_NEIGHBOR {
                    continue;
                }
                let neighbor = neighbor as usize;
                match b.point[neighbor] {
                    0 => {
                        if !seen[neighbor] {
                            seen[neighbor] = true;
                            stack[sp] = neighbor as u8;
                            sp += 1;
                        }
                    }
                    1 => touch_b = true,
                    _ => touch_w = true,
                }
            }
        }
        let color = if touch_b == touch_w {
            0
        } else if touch_b {
            1
        } else {
            2
        };
        for &point in region[..region_len].iter() {
            owner[point as usize] = color;
        }
    }
    owner
}

/// Chinese area scoring: (black points, white points) = stones + surrounded
/// empty regions, komi NOT included.
pub fn area(b: &Board) -> (i32, i32) {
    let mut black = 0i32;
    let mut white = 0i32;
    for owner in ownership(b) {
        if owner == 1 {
            black += 1;
        } else if owner == 2 {
            white += 1;
        }
    }
    (black, white)
}

/// Final black-minus-white margin times 2, komi included (komi 6.5 => the
/// result is always an odd number).
pub fn margin_x2(b: &Board) -> i32 {
    let (bs, ws) = area(b);
    2 * (bs - ws) - (2.0 * KOMI) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Play an alternating move sequence starting with black; PASS entries
    /// (81) fill the opponent's turn. Returns Err(index) on first illegal move.
    fn seq(moves: &[i32]) -> Result<Board, usize> {
        let mut b = Board::new();
        for (i, &m) in moves.iter().enumerate() {
            if m == PASS {
                b.play_pass();
            } else {
                match b.try_play(m as usize) {
                    Some((nb, _, _)) => b = nb,
                    None => return Err(i),
                }
            }
        }
        Ok(b)
    }

    #[test]
    fn capture_single_stone() {
        // B39 W40 B41 Wpass B31 Wpass B49 -> white 40 captured.
        let b = seq(&[39, 40, 41, PASS, 31, PASS, 49]).unwrap();
        assert_eq!(b.point[40], 0);
        assert_eq!(b.captures[1], 1);
        assert_eq!(b.captures[2], 0);
    }

    #[test]
    fn capture_group_of_two() {
        // Surround the white group 40+41 with black on all six outside points.
        let b = seq(&[39, 40, 42, 41, 31, PASS, 32, PASS, 49, PASS, 50]).unwrap();
        assert_eq!(b.point[40], 0);
        assert_eq!(b.point[41], 0);
        assert_eq!(b.captures[1], 2);
    }

    #[test]
    fn suicide_is_illegal() {
        // White surrounds point 40 on all four sides; black 40 would be suicide.
        let b = seq(&[0, 39, 1, 41, 2, 31, 3, 49]).unwrap();
        assert!(b.try_play(40).is_none());
        // Same point is legal for white (own eyespace fill is not suicide).
        let mut b2 = b;
        b2.to_move = 2;
        assert!(b2.try_play(40).is_some());
    }

    #[test]
    fn occupied_point_illegal() {
        let b = seq(&[40, 41]).unwrap();
        assert!(b.try_play(40).is_none());
    }

    #[test]
    fn simple_ko_immediate_recapture_banned_then_reallowed() {
        // Build a classic ko: black 30,38,48,40 white 31,41,49; W39 captures 40.
        let b7 = seq(&[30, 31, 38, 41, 48, 49, 40]).unwrap();
        // White captures the ko.
        let (b8, cap, cap_pt) = b7.try_play(39).unwrap();
        assert_eq!(cap, 1);
        assert_eq!(cap_pt, 40);
        assert_eq!(b8.point[40], 0);
        assert_eq!(b8.ko, 40);
        // Immediate recapture is illegal.
        assert!(b8.try_play(40).is_none());
        // A move elsewhere lifts the ban.
        let (b9, _, _) = b8.try_play(0).unwrap();
        assert_eq!(b9.ko, 81);
        let (b10, _, _) = b9.try_play(1).unwrap();
        // Recapture now legal and restores a black stone at 40.
        let (b11, cap2, _) = b10.try_play(40).unwrap();
        assert_eq!(cap2, 1);
        assert_eq!(b11.point[39], 0);
        assert_eq!(b11.captures[1], 1);
        assert_eq!(b11.captures[2], 1);
    }

    #[test]
    fn area_scoring_and_margin() {
        // Only black stones on the board: all 78 empty points are black territory.
        let b = seq(&[0, PASS, 10, PASS, 40, PASS]).unwrap();
        let (bs, ws) = area(&b);
        assert_eq!(bs, 81);
        assert_eq!(ws, 0);
        assert_eq!(margin_x2(&b), 149);
        // Only white stones.
        let b = seq(&[PASS, 40, PASS, 41, PASS, PASS]).unwrap();
        let (bs, ws) = area(&b);
        assert_eq!(bs, 0);
        assert_eq!(ws, 81);
        assert_eq!(margin_x2(&b), -175);
    }

    #[test]
    fn neutral_region_shared() {
        // A lone black stone and a lone white stone far apart; every empty
        // region borders both colors => only the two stones score.
        let b = seq(&[0, 80]).unwrap();
        let (bs, ws) = area(&b);
        assert_eq!(bs, 1);
        assert_eq!(ws, 1);
        assert_eq!(margin_x2(&b), -13);
    }

    #[test]
    fn pass_last_move_disables_locality_bonus() {
        // last_move = 81 (pass) is not a coordinate: weights must be exactly
        // the same as with no last move at all, and must not panic.
        let b = seq(&[40, PASS]).unwrap();
        assert_eq!(b.last_move, PASS);
        let mut c = b;
        c.last_move = -1;
        for pt in 0..81usize {
            if b.point[pt] != 0 {
                continue;
            }
            let (wp, lp) = b.move_features(pt);
            let (wc, lc) = c.move_features(pt);
            assert!(lp && lc);
            assert!((wp - wc).abs() < 1e-6, "pt {pt}: pass {wp} vs none {wc}");
        }
    }

    #[test]
    fn liberty_report_marks_groups_and_shared_liberties() {
        let empty = Board::new();
        assert!(empty.liberty_report().iter().all(|&value| value == 0));

        let mut corner = Board::new();
        corner.point[0] = 1;
        assert_eq!(corner.liberty_report()[0], 2);
        corner.point[0] = 2;
        assert_eq!(
            corner.liberty_report()[0],
            2,
            "both colors use the same rules"
        );

        let mut edge = Board::new();
        edge.point[1] = 1;
        assert_eq!(edge.liberty_report()[1], 3);
        let mut center = Board::new();
        center.point[40] = 1;
        assert_eq!(
            center.liberty_report()[40],
            3,
            "four liberties use the capped value"
        );

        let mut group = Board::new();
        group.point[40] = 1;
        group.point[41] = 1;
        for &point in &[31, 32, 42, 49] {
            group.point[point] = 2;
        }
        let report = group.liberty_report();
        assert_eq!(report[40], 2);
        assert_eq!(report[41], 2, "connected stones share one group result");
        assert_eq!(
            report[39], 0,
            "empty liberty points keep the empty sentinel"
        );
        assert_eq!(report[50], 0);

        group.point[39] = 2;
        let report = group.liberty_report();
        assert_eq!(report[40], 1);
        assert_eq!(report[41], 1);
    }

    #[test]
    fn ownership_matches_area_scoring() {
        let empty = Board::new();
        assert!(ownership(&empty).iter().all(|&owner| owner == 0));
        assert_eq!(area(&empty), (0, 0));

        let mut black = Board::new();
        black.point[40] = 1;
        assert!(ownership(&black)[..black.points()]
            .iter()
            .all(|&owner| owner == 1));
        assert_eq!(area(&black), (81, 0));

        let mut shared = Board::new();
        shared.point[0] = 2;
        shared.point[40] = 1;
        shared.point[41] = 1;
        let owner = ownership(&shared);
        assert_eq!(owner[0], 2);
        assert_eq!(owner[40], 1);
        assert_eq!(owner[41], 1);
        assert_eq!(owner[1], 0, "a region touching both colors is neutral");
        assert_eq!(area(&shared), (2, 1));

        let mut eye = Board::new();
        eye.point[1] = 2;
        eye.point[9] = 2;
        eye.point[40] = 1;
        let owner = ownership(&eye);
        assert_eq!(
            owner[0], 2,
            "a one-point eye belongs to its surrounding color"
        );
        assert_eq!(area(&eye), (1, 3));

        let captured = seq(&[39, 40, 41, PASS, 31, PASS, 49]).unwrap();
        let owner = ownership(&captured);
        let black = owner.iter().filter(|&&value| value == 1).count() as i32;
        let white = owner.iter().filter(|&&value| value == 2).count() as i32;
        assert_eq!(area(&captured), (black, white));
    }

    #[test]
    fn eye_detection() {
        // Corner eye: black stones at 1 and 9 make point 0 a one-point eye.
        let b = seq(&[1, PASS, 9, PASS]).unwrap();
        assert!(b.is_eye_for(0, 1));
        assert!(!b.is_eye_for(0, 2));
        // Center eye: black 39,41,31,49 around 40; one white diagonal keeps
        // it an eye (bad <= 1), two white diagonals make it a false eye.
        let mut b = seq(&[39, PASS, 41, PASS, 31, PASS, 49, PASS]).unwrap();
        assert!(b.is_eye_for(40, 1));
        b.point[30] = 2; // white diagonal (3,3)
        assert!(b.is_eye_for(40, 1));
        b.point[32] = 2; // second white diagonal (3,5)
        assert!(!b.is_eye_for(40, 1));
    }
}
