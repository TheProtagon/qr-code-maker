//! Helpers shared by the integration tests. Each test file uses only some of them.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Build the field map `core::build_payload` takes from `(name, value)` pairs.
pub fn fields(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A fresh, empty folder under the system temp dir, removed again when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("qrmaker-test-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Small deterministic PRNG (xorshift64*) for property-style tests: same seed, same cases, every run.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    /// A string of 0..max_len characters, weighted towards the characters payload escaping cares about:
    /// separators, backslashes, quotes, line breaks, whitespace of several kinds, non-ASCII and emoji.
    pub fn tricky_string(&mut self, max_len: usize) -> String {
        const POOL: &[char] = &[
            'a', 'Z', '0', '9', ' ', '\\', ';', ',', ':', '"', '\'', '\n', '\r', '\t', '&', '?', '=', '#', '%',
            '+', '/', '~', '_', '.', '-', '!', '(', ')', '*', '\u{a0}', '\u{85}', '\u{feff}', '\u{200b}',
            '\u{3000}', 'é', 'ß', 'ส', '中', '😀', '🍵',
        ];
        let len = self.below(max_len + 1);
        (0..len).map(|_| POOL[self.below(POOL.len())]).collect()
    }
}
