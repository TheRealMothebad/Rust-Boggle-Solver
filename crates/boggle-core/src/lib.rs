//! Boggle solving over a minimized DAWG.
//!
//! This crate performs no I/O. The build-time half (`trie`, `dawg::Builder`)
//! turns a list of words into a compact byte blob; the runtime half
//! (`Dawg`, `solver`) consumes that blob as a plain `&[u8]`. That split is what
//! lets the same solver run natively and in WebAssembly.

pub mod dawg;
pub mod solver;
pub mod trie;

pub use dawg::Dawg;
pub use solver::{solve, Found, QMode};
pub use trie::Trie;

/// Letters are stored as 0..=25 rather than ASCII throughout.
pub const ALPHABET: usize = 26;

/// Encode an ASCII letter as 0..=25. Accepts either case.
#[inline]
pub fn encode(c: u8) -> Option<u8> {
    match c {
        b'a'..=b'z' => Some(c - b'a'),
        b'A'..=b'Z' => Some(c - b'A'),
        _ => None,
    }
}

/// Decode 0..=25 back to a lowercase ASCII letter.
#[inline]
pub fn decode(l: u8) -> u8 {
    l + b'a'
}

/// Encode a whole word, rejecting anything outside `[a-zA-Z]`.
pub fn encode_word(s: &str) -> Option<Vec<u8>> {
    s.bytes().map(encode).collect()
}

/// Decode a slice of 0..=25 letters into a `String`.
pub fn decode_word(letters: &[u8]) -> String {
    letters.iter().map(|&l| decode(l) as char).collect()
}
