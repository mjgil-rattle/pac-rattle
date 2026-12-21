//! Core probabilistic types, measure-theoretic primitives, and verified PRNG.
use serde::{Deserialize, Serialize};
use std::marker::PhantomData;

/// Represents an interval bound [min, max] for deterministic measurement specifications.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Interval<T> {
    pub min: T,
    pub max: T,
}

impl<T: PartialOrd> Interval<T> {
    pub fn new(min: T, max: T) -> Self {
        assert!(min <= max, "Interval min must be <= max");
        Self { min, max }
    }

    pub fn contains(&self, val: T) -> bool {
        val >= self.min && val <= self.max
    }
}

/// A verified, deterministic pseudo-random number generator based on PCG-64 (Minimal).
#[derive(Debug, Clone)]
pub struct VerifiedRng {
    state: u64,
    inc: u64,
}

impl VerifiedRng {
    pub fn new(seed: u64) -> Self {
        let mut rng = Self {
            state: 0,
            inc: (seed << 1) | 1,
        };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old_state = self.state;
        self.state = old_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(self.inc);
        let xorshifted = (((old_state >> 18) ^ old_state) >> 27) as u32;
        let rot = (old_state >> 59) as u32;
        (xorshifted >> rot) | (xorshifted << ((!rot).wrapping_add(1) & 31))
    }

    pub fn next_f64(&mut self) -> f64 {
        let u = ((self.next_u32() as u64) << 21) | (self.next_u32() as u64 >> 11);
        (u as f64) / (1u64 << 53) as f64
    }

    pub fn sample_range(&mut self, min: f64, max: f64) -> f64 {
        min + self.next_f64() * (max - min)
    }

    pub fn sample_sphere(&mut self) -> [f64; 3] {
        loop {
            let x = self.sample_range(-1.0, 1.0);
            let y = self.sample_range(-1.0, 1.0);
            let z = self.sample_range(-1.0, 1.0);
            let r2 = x * x + y * y + z * z;
            if r2 > 0.001 && r2 <= 1.0 {
                let r = r2.sqrt();
                return [x / r, y / r, z / r];
            }
        }
    }
}

/// Monadic representation of a probabilistic computation over a sample space.
pub struct Rand<T: 'static> {
    computation: Box<dyn Fn(&mut VerifiedRng) -> T>,
}

impl<T: 'static> Rand<T> {
    pub fn new<F>(f: F) -> Self
    where
        F: Fn(&mut VerifiedRng) -> T + 'static,
    {
        Self {
            computation: Box::new(f),
        }
    }

    pub fn sample(&self, rng: &mut VerifiedRng) -> T {
        (self.computation)(rng)
    }

    pub fn map<U, F>(self, f: F) -> Rand<U>
    where
        F: Fn(T) -> U + 'static,
        U: 'static,
    {
        Rand::new(move |rng| f(self.sample(rng)))
    }
}

/// An empirical sample of N independent, identically distributed (i.i.d.) observations.
#[derive(Debug, Clone)]
pub struct Sample<T, const N: usize> {
    pub data: Vec<T>,
    /// Carries the compile-time sample size `N` without affecting the sample layout.
    _size: PhantomData<[(); N]>,
}

impl<T, const N: usize> Sample<T, N> {
    pub fn new(data: Vec<T>) -> Self {
        assert_eq!(data.len(), N, "Sample size must strictly match N={}", N);
        Self {
            data,
            _size: PhantomData,
        }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.data.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_contains_bounds() {
        let i = Interval::new(10.0, 20.0);
        assert!(i.contains(10.0));
        assert!(i.contains(15.0));
        assert!(i.contains(20.0));
        assert!(!i.contains(9.99));
        assert!(!i.contains(20.01));
    }

    #[test]
    #[should_panic(expected = "Interval min must be <= max")]
    fn interval_rejects_inverted_bounds() {
        let _ = Interval::new(20.0, 10.0);
    }

    #[test]
    fn rng_is_reproducible_for_a_seed() {
        let mut a = VerifiedRng::new(42);
        let mut b = VerifiedRng::new(42);
        for _ in 0..64 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    #[test]
    fn rng_streams_differ_between_seeds() {
        let mut a = VerifiedRng::new(1);
        let mut b = VerifiedRng::new(2);
        let a_draw: Vec<u32> = (0..8).map(|_| a.next_u32()).collect();
        let b_draw: Vec<u32> = (0..8).map(|_| b.next_u32()).collect();
        assert_ne!(a_draw, b_draw);
    }

    #[test]
    fn next_f64_stays_in_unit_interval() {
        let mut rng = VerifiedRng::new(7);
        for _ in 0..1000 {
            let v = rng.next_f64();
            assert!((0.0..1.0).contains(&v), "draw out of range: {}", v);
        }
    }

    #[test]
    fn sample_range_respects_bounds() {
        let mut rng = VerifiedRng::new(9);
        for _ in 0..1000 {
            let v = rng.sample_range(-0.5, 0.25);
            assert!((-0.5..=0.25).contains(&v), "draw out of range: {}", v);
        }
    }

    #[test]
    fn sample_sphere_returns_unit_vectors() {
        let mut rng = VerifiedRng::new(11);
        for _ in 0..500 {
            let [x, y, z] = rng.sample_sphere();
            let norm = (x * x + y * y + z * z).sqrt();
            assert!((norm - 1.0).abs() < 1e-9, "norm was {}", norm);
        }
    }

    #[test]
    fn rand_maps_over_its_computation() {
        let mut rng = VerifiedRng::new(3);
        let r = Rand::new(|rng: &mut VerifiedRng| rng.next_f64());
        let doubled = r.map(|v| v * 2.0);
        let value = doubled.sample(&mut rng);
        assert!((0.0..2.0).contains(&value));
    }

    #[test]
    fn sample_enforces_its_compile_time_size() {
        let s = Sample::<u8, 3>::new(vec![1, 2, 3]);
        assert_eq!(s.iter().copied().sum::<u8>(), 6);
    }

    #[test]
    #[should_panic(expected = "Sample size must strictly match N=3")]
    fn sample_rejects_wrong_length() {
        let _ = Sample::<u8, 3>::new(vec![1, 2]);
    }
}
