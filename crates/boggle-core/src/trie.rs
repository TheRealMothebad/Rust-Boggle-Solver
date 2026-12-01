//! A plain trie, used only as the build-time intermediate that the DAWG
//! minimizer consumes. Deliberately memory-hungry (a fixed 26-way fanout per
//! node) in exchange for simple, fast insertion; it never ships to a client.

use crate::ALPHABET;

/// Sentinel for "no child on this letter".
pub const NONE: u32 = u32::MAX;

#[derive(Clone)]
pub struct TrieNode {
    pub child: [u32; ALPHABET],
    pub is_word: bool,
}

impl TrieNode {
    fn empty() -> Self {
        TrieNode { child: [NONE; ALPHABET], is_word: false }
    }
}

pub struct Trie {
    pub nodes: Vec<TrieNode>,
    words: usize,
}

impl Default for Trie {
    fn default() -> Self {
        Self::new()
    }
}

impl Trie {
    /// Node 0 is always the root.
    pub fn new() -> Self {
        Trie { nodes: vec![TrieNode::empty()], words: 0 }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn word_count(&self) -> usize {
        self.words
    }

    /// Insert a word given as letters in 0..=25. Duplicates are harmless but
    /// are not counted twice.
    pub fn insert(&mut self, word: &[u8]) {
        if word.is_empty() {
            return;
        }
        let mut cur = 0usize;
        for &l in word {
            debug_assert!((l as usize) < ALPHABET);
            let next = self.nodes[cur].child[l as usize];
            cur = if next == NONE {
                self.nodes.push(TrieNode::empty());
                let idx = self.nodes.len() - 1;
                self.nodes[cur].child[l as usize] = idx as u32;
                idx
            } else {
                next as usize
            };
        }
        if !self.nodes[cur].is_word {
            self.nodes[cur].is_word = true;
            self.words += 1;
        }
    }

    /// Walk the trie to check membership. Used by tests to verify the DAWG
    /// against its source trie.
    pub fn contains(&self, word: &[u8]) -> bool {
        let mut cur = 0usize;
        for &l in word {
            match self.nodes[cur].child[l as usize] {
                NONE => return false,
                next => cur = next as usize,
            }
        }
        self.nodes[cur].is_word
    }
}
