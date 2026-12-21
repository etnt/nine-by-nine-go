//! Deterministic seeded RNG (SplitMix64). No external dependencies.

/// Small, fast, fully deterministic PRNG. Same seed => same sequence.
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng {
            state: (seed as u64) ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_sequence() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut r = Rng::new(1);
        let mut prev = r.next_u64();
        for _ in 0..100 {
            let x = r.next_u64();
            assert_ne!(x, prev);
            prev = x;
        }
    }

    #[test]
    fn f32_in_range() {
        let mut r = Rng::new(99);
        for _ in 0..1000 {
            let f = r.next_f32();
            assert!((0.0..1.0).contains(&f));
        }
    }
}
