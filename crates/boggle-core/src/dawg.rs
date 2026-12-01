//! A minimized DAWG (directed acyclic word graph) and its wire format.
//!
//! # Why an edge list rather than a node array
//!
//! The obvious layout is one record per node holding a 26-bit child bitmask
//! plus the index of its first child, so descent is a `popcount`. That
//! requires a node's children to be adjacent in the array — which is
//! incompatible with suffix merging, because a shared node would have to sit
//! next to two different sibling sets at once.
//!
//! So the array elements are *edges*, and a node is simply the index at which
//! its outgoing-edge run begins. Sharing a node means sharing its whole run,
//! and nothing needs to be adjacent to two things. Each edge is one `u32`:
//!
//! ```text
//!   bits  0..=4   letter, 0..=25 (31 marks the sentinel)
//!   bit      5    the destination node terminates a word
//!   bit      6    this is the last edge in its run
//!   bits  7..=31  destination = index of that node's first edge
//! ```
//!
//! `is_word` lives on the in-edge rather than the node because minimization
//! only merges nodes that agree on it, so every in-edge of a node carries the
//! same value.
//!
//! Index 0 is reserved as a sentinel edge whose letter is 31. A node with no
//! children points there, and because runs are sorted by letter, the ordinary
//! "letter greater than the one we want" early-out rejects it without needing
//! a special case.

use std::collections::{HashMap, VecDeque};

use crate::trie::{Trie, NONE};
use crate::ALPHABET;

const LETTER_MASK: u32 = 0x1F;
const IS_WORD: u32 = 1 << 5;
const IS_LAST: u32 = 1 << 6;
const DEST_SHIFT: u32 = 7;
const MAX_DEST: u32 = (1 << 25) - 1;
const SENTINEL_LETTER: u32 = 31;

/// A node with no outgoing edges points at the sentinel.
pub const NO_CHILDREN: u32 = 0;

const MAGIC: &[u8; 4] = b"BGDG";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 20;

/// One canonical node, produced by minimization.
struct MinNode {
    /// `(letter, canonical child id)`, ascending by letter.
    children: Vec<(u8, u32)>,
    is_word: bool,
}

pub struct Dawg {
    edges: Vec<u32>,
    root: u32,
    words: u32,
}

impl Dawg {
    /// Minimize a trie by merging structurally identical subtrees, then lay
    /// the result out as an edge list.
    pub fn from_trie(trie: &Trie) -> Dawg {
        let mut m = Minimizer {
            trie,
            register: HashMap::new(),
            nodes: Vec::new(),
        };
        let root = m.visit(0);
        let nodes = m.nodes;
        Self::layout(&nodes, root, trie.word_count() as u32)
    }

    fn layout(nodes: &[MinNode], root: u32, words: u32) -> Dawg {
        // Breadth-first so that a node's children land near it in memory.
        let mut start = vec![u32::MAX; nodes.len()];
        let mut order: Vec<u32> = Vec::new();
        let mut seen = vec![false; nodes.len()];
        let mut queue = VecDeque::new();

        if !nodes[root as usize].children.is_empty() {
            seen[root as usize] = true;
            queue.push_back(root);
        }
        while let Some(n) = queue.pop_front() {
            order.push(n);
            for &(_, c) in &nodes[n as usize].children {
                if !seen[c as usize] && !nodes[c as usize].children.is_empty() {
                    seen[c as usize] = true;
                    queue.push_back(c);
                }
            }
        }

        // Edge 0 is the sentinel, so runs start at 1.
        let mut cursor = 1u32;
        for &n in &order {
            start[n as usize] = cursor;
            cursor += nodes[n as usize].children.len() as u32;
        }
        for (i, node) in nodes.iter().enumerate() {
            if node.children.is_empty() {
                start[i] = NO_CHILDREN;
            }
        }

        let mut edges = vec![0u32; cursor as usize];
        edges[0] = SENTINEL_LETTER | IS_LAST;
        for &n in &order {
            let base = start[n as usize] as usize;
            let kids = &nodes[n as usize].children;
            for (i, &(letter, child)) in kids.iter().enumerate() {
                let dest = start[child as usize];
                assert!(dest <= MAX_DEST, "dawg too large: dest {dest} exceeds 25 bits");
                let mut e = letter as u32;
                if nodes[child as usize].is_word {
                    e |= IS_WORD;
                }
                if i + 1 == kids.len() {
                    e |= IS_LAST;
                }
                e |= dest << DEST_SHIFT;
                edges[base + i] = e;
            }
        }

        Dawg { edges, root: start[root as usize], words }
    }

    /// Index of the root's edge run.
    #[inline]
    pub fn root(&self) -> u32 {
        self.root
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn word_count(&self) -> u32 {
        self.words
    }

    /// Follow `letter` out of the node whose run starts at `node`.
    ///
    /// Runs are short (a couple of edges on average) and scanned sequentially,
    /// which beats a bitmask probe in practice.
    #[inline]
    pub fn edge(&self, node: u32, letter: u8) -> Option<u32> {
        let mut i = node as usize;
        loop {
            let e = self.edges[i];
            let l = (e & LETTER_MASK) as u8;
            if l == letter {
                return Some(e);
            }
            // Runs are sorted, so a larger letter means `letter` is absent.
            // The sentinel's letter (31) exits here too.
            if l > letter {
                return None;
            }
            if e & IS_LAST != 0 {
                return None;
            }
            i += 1;
        }
    }

    #[inline]
    pub fn dest(edge: u32) -> u32 {
        edge >> DEST_SHIFT
    }

    #[inline]
    pub fn is_word(edge: u32) -> bool {
        edge & IS_WORD != 0
    }

    /// Membership test, for verifying a DAWG against the word list it came from.
    pub fn contains(&self, word: &[u8]) -> bool {
        let mut node = self.root;
        let mut last = None;
        for &l in word {
            match self.edge(node, l) {
                None => return false,
                Some(e) => {
                    last = Some(e);
                    node = Self::dest(e);
                }
            }
        }
        last.map(Self::is_word).unwrap_or(false)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + self.edges.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&self.root.to_le_bytes());
        out.extend_from_slice(&(self.edges.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.words.to_le_bytes());
        for e in &self.edges {
            out.extend_from_slice(&e.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(b: &[u8]) -> Result<Dawg, String> {
        if b.len() < HEADER_LEN {
            return Err(format!("blob too short: {} bytes", b.len()));
        }
        if &b[0..4] != MAGIC {
            return Err("bad magic: not a boggle dawg".into());
        }
        let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let version = u32_at(4);
        if version != VERSION {
            return Err(format!("unsupported version {version}, expected {VERSION}"));
        }
        let root = u32_at(8);
        let n_edges = u32_at(12) as usize;
        let words = u32_at(16);

        let want = HEADER_LEN + n_edges * 4;
        if b.len() < want {
            return Err(format!("truncated: have {} bytes, need {}", b.len(), want));
        }
        if n_edges == 0 {
            return Err("dawg has no edges".into());
        }
        if root as usize >= n_edges {
            return Err(format!("root {root} out of range ({n_edges} edges)"));
        }

        let mut edges = Vec::with_capacity(n_edges);
        for i in 0..n_edges {
            edges.push(u32_at(HEADER_LEN + i * 4));
        }
        // Every destination must be in range, so traversal can skip bounds checks
        // on well-formed input and still never read out of the array.
        for (i, &e) in edges.iter().enumerate() {
            let d = Dawg::dest(e) as usize;
            if d >= n_edges {
                return Err(format!("edge {i} points to {d}, out of range"));
            }
        }
        Ok(Dawg { edges, root, words })
    }
}

struct Minimizer<'a> {
    trie: &'a Trie,
    register: HashMap<Vec<u32>, u32>,
    nodes: Vec<MinNode>,
}

impl Minimizer<'_> {
    /// Post-order: canonicalize every child before building this node's key, so
    /// identical subtrees have already collapsed to the same ids by the time we
    /// look ourselves up.
    fn visit(&mut self, t: usize) -> u32 {
        let child = self.trie.nodes[t].child;
        let is_word = self.trie.nodes[t].is_word;

        let mut children = Vec::new();
        for (l, &c) in child.iter().enumerate().take(ALPHABET) {
            if c != NONE {
                let canon = self.visit(c as usize);
                children.push((l as u8, canon));
            }
        }

        let mut key = Vec::with_capacity(1 + children.len() * 2);
        key.push(is_word as u32);
        for &(l, c) in &children {
            key.push(l as u32);
            key.push(c);
        }
        if let Some(&id) = self.register.get(&key) {
            return id;
        }
        self.nodes.push(MinNode { children, is_word });
        let id = (self.nodes.len() - 1) as u32;
        self.register.insert(key, id);
        id
    }
}
