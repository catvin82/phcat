use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// Deterministic RNG whose entire position is captured by a single `u64` state.
///
/// Each draw reseeds a fresh `StdRng` from the current `state`, draws the value,
/// and stores that drawn value as the new `state`. Because the state fully
/// determines the next draw, `state()` / `set_state()` round-trip the exact
/// remaining sequence (see `state_roundtrips`).
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        SeededRng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut rng = StdRng::seed_from_u64(self.state);
        let v: u64 = rng.gen();
        self.state = v;
        v
    }

    pub fn next_f32(&mut self) -> f32 {
        let mut rng = StdRng::seed_from_u64(self.state);
        let v: f32 = rng.gen();
        // Advance the state so subsequent draws differ.
        self.state = rng.gen::<u64>();
        v
    }

    pub fn gen_range(&mut self, lo: f32, hi: f32) -> f32 {
        let mut rng = StdRng::seed_from_u64(self.state);
        let v: f32 = rng.gen_range(lo..hi);
        self.state = rng.gen::<u64>();
        v
    }

    /// `f64` range draw.
    ///
    /// Treasury and the qualitative level multipliers are `f64`, so the
    /// resolvers need an `f64` draw rather than a cast at every call site.
    pub fn gen_range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        let mut rng = StdRng::seed_from_u64(self.state);
        let v: f64 = rng.gen_range(lo..hi);
        self.state = rng.gen::<u64>();
        v
    }

    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn set_state(&mut self, s: u64) {
        self.state = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = SeededRng::new(7);
        let mut b = SeededRng::new(7);
        assert_eq!(a.next_u64(), b.next_u64());
        assert_eq!(a.next_f32(), b.next_f32());
    }

    #[test]
    fn state_roundtrips() {
        let mut r = SeededRng::new(1);
        r.next_u64();
        let s = r.state();
        let mut r2 = SeededRng::new(0);
        r2.set_state(s);
        assert_eq!(r.next_u64(), r2.next_u64());
    }
}