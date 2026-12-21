//! Zobrist hashing for positional superko detection. Keys are generated
//! deterministically at first use (SplitMix64), so games are reproducible.

use std::sync::OnceLock;

use crate::board::Board;
use crate::rng::Rng;

static KEYS: OnceLock<[u64; 162]> = OnceLock::new();

fn keys() -> &'static [u64; 162] {
    KEYS.get_or_init(|| {
        let mut rng = Rng::new(0x2026_0101);
        let mut t = [0u64; 162];
        for k in t.iter_mut() {
            *k = rng.next_u64();
        }
        t
    })
}

/// Hash of the stone configuration only (positional superko, side to move
/// not included).
pub fn hash(b: &Board) -> u64 {
    let k = keys();
    let mut h = 0u64;
    for i in 0..81usize {
        let c = b.point[i];
        if c != 0 {
            h ^= k[i * 2 + (c - 1) as usize];
        }
    }
    h
}
