//! Depth-first board search over a minimized DAWG.
//!
//! The search carries one mutable word buffer and one mutable path buffer,
//! pushing and popping as it descends rather than cloning at every node, and
//! tracks visited cells in a `u16` bitmask rather than a list of positions.
//!
//! Note that **word length and path length are not the same number**: a `q`
//! cell can contribute two letters (`qu`) while consuming one cell. Scoring
//! and the minimum-length filter both key off the word, never the path.

use std::collections::HashMap;

use crate::dawg::Dawg;
use crate::{decode_word, encode};

pub const SIZE: usize = 4;
pub const CELLS: usize = SIZE * SIZE;

const Q: u8 = 16; // 'q' - 'a'
const U: u8 = 20; // 'u' - 'a'

/// How a `q` cell is allowed to behave.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum QMode {
    /// A `q` cell may act as either `q` or `qu`. Finds the union of both
    /// readings, which is a superset of what either alone would find.
    #[default]
    Both,
    /// A `q` cell always carries its `u`, as on a physical Boggle die.
    QuOnly,
    /// A `q` cell is just the letter `q`.
    PlainOnly,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub word: String,
    /// Cells walked, in order. Shorter than `word` when a `q` cell spelled `qu`.
    pub path: Vec<u8>,
    pub score: u32,
}

/// Standard Boggle scoring.
pub fn score(word_len: usize) -> u32 {
    match word_len {
        0..=2 => 0,
        3 | 4 => 1,
        5 => 2,
        6 => 3,
        7 => 5,
        _ => 11,
    }
}

/// Solve a board given as 16 letters in 0..=25, row-major.
///
/// Results are deduplicated by word (a word reachable by several paths keeps
/// the first path found) and sorted longest-first, then alphabetically.
pub fn solve(dawg: &Dawg, board: &[u8; CELLS], q: QMode, min_len: usize) -> Vec<Found> {
    let (neighbors, n_neighbors) = neighbor_table();
    let mut s = Search {
        dawg,
        board: *board,
        neighbors,
        n_neighbors,
        q,
        min_len,
        word: Vec::with_capacity(CELLS * 2),
        path: Vec::with_capacity(CELLS),
        out: HashMap::new(),
    };

    let root = dawg.root();
    for cell in 0..CELLS {
        s.enter(cell, root, 0);
    }

    let mut found: Vec<Found> = s
        .out
        .into_iter()
        .map(|(word, path)| Found { score: score(word.len()), word: decode_word(&word), path })
        .collect();
    found.sort_by(|a, b| {
        b.word.len().cmp(&a.word.len()).then_with(|| a.word.cmp(&b.word))
    });
    found
}

/// Solve a board given as a 16-character `[a-zA-Z]` string, row-major.
pub fn solve_str(
    dawg: &Dawg,
    board: &str,
    q: QMode,
    min_len: usize,
) -> Result<Vec<Found>, String> {
    let letters: Vec<u8> = board.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if letters.len() != CELLS {
        return Err(format!("board must be {CELLS} letters, got {}", letters.len()));
    }
    let mut cells = [0u8; CELLS];
    for (i, &b) in letters.iter().enumerate() {
        cells[i] = encode(b).ok_or_else(|| format!("cell {i}: {:?} is not a letter", b as char))?;
    }
    Ok(solve(dawg, &cells, q, min_len))
}

struct Search<'a> {
    dawg: &'a Dawg,
    board: [u8; CELLS],
    neighbors: [[u8; 8]; CELLS],
    n_neighbors: [u8; CELLS],
    q: QMode,
    min_len: usize,
    word: Vec<u8>,
    path: Vec<u8>,
    out: HashMap<Vec<u8>, Vec<u8>>,
}

impl Search<'_> {
    /// Step onto `cell` from the DAWG node whose run starts at `node`.
    fn enter(&mut self, cell: usize, node: u32, visited: u16) {
        let c = self.board[cell];
        let Some(e) = self.dawg.edge(node, c) else { return };

        let visited = visited | (1 << cell);
        self.path.push(cell as u8);

        // This cell contributes its own letter.
        if c != Q || self.q != QMode::QuOnly {
            self.word.push(c);
            self.expand(cell, Dawg::dest(e), Dawg::is_word(e), visited);
            self.word.pop();
        }

        // A `q` cell may instead contribute "qu", consuming the same one cell
        // but descending two levels. Only taken if `u` genuinely follows in the
        // DAWG, so this can never invent a word.
        if c == Q && self.q != QMode::PlainOnly {
            if let Some(eu) = self.dawg.edge(Dawg::dest(e), U) {
                self.word.push(Q);
                self.word.push(U);
                self.expand(cell, Dawg::dest(eu), Dawg::is_word(eu), visited);
                self.word.pop();
                self.word.pop();
            }
        }

        self.path.pop();
    }

    /// Record the current word if it is one, then walk to unvisited neighbours.
    fn expand(&mut self, cell: usize, node: u32, is_word: bool, visited: u16) {
        if is_word && self.word.len() >= self.min_len && !self.out.contains_key(&self.word) {
            self.out.insert(self.word.clone(), self.path.clone());
        }
        for i in 0..self.n_neighbors[cell] as usize {
            let next = self.neighbors[cell][i] as usize;
            if visited & (1 << next) == 0 {
                self.enter(next, node, visited);
            }
        }
    }
}

fn neighbor_table() -> ([[u8; 8]; CELLS], [u8; CELLS]) {
    let mut table = [[0u8; 8]; CELLS];
    let mut counts = [0u8; CELLS];
    let n = SIZE as i32;
    for cell in 0..CELLS {
        let (x, y) = ((cell % SIZE) as i32, (cell / SIZE) as i32);
        let mut k = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && nx < n && ny >= 0 && ny < n {
                    table[cell][k] = (ny * n + nx) as u8;
                    k += 1;
                }
            }
        }
        counts[cell] = k as u8;
    }
    (table, counts)
}
