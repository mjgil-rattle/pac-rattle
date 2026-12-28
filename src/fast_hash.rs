//! A small, fast, deterministic non-cryptographic hasher for the integer keys
//! the geometry audits hash (edges, vertices, grid cells, coordinates).
//!
//! The default std SipHash dominates the runtime of topology checks on large
//! meshes. Nothing here hashes attacker-controlled collections in a way that
//! needs a secret seed, and a fixed seed makes audit output deterministic.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

#[derive(Default)]
pub(crate) struct FastHasher(u64);

impl FastHasher {
    #[inline]
    fn mix(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.mix(byte as u64);
        }
    }
    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.mix(value as u64);
    }
    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.mix(value as u64);
    }
    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.mix(value);
    }
    #[inline]
    fn write_u128(&mut self, value: u128) {
        self.mix(value as u64);
        self.mix((value >> 64) as u64);
    }
    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.mix(value as u64);
    }
    #[inline]
    fn write_i32(&mut self, value: i32) {
        self.mix(value as u64);
    }
    #[inline]
    fn write_i64(&mut self, value: i64) {
        self.mix(value as u64);
    }
    #[inline]
    fn write_isize(&mut self, value: isize) {
        self.mix(value as u64);
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
pub(crate) type FastSet<K> = HashSet<K, BuildHasherDefault<FastHasher>>;
