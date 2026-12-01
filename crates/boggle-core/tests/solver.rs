//! The important test here is `matches_brute_force`: the DFS is validated
//! against an independent enumeration of every simple path on the board, so a
//! pruning bug in the fast path cannot hide.

use std::collections::HashSet;

use boggle_core::solver::{solve, solve_str, CELLS, SIZE};
use boggle_core::{decode_word, encode_word, Dawg, QMode, Trie};

const Q: u8 = 16;
const U: u8 = 20;

fn dict(words: &[&str]) -> (Dawg, HashSet<String>) {
    let mut trie = Trie::new();
    for w in words {
        trie.insert(&encode_word(w).unwrap());
    }
    (Dawg::from_trie(&trie), words.iter().map(|s| s.to_string()).collect())
}

fn board(s: &str) -> [u8; CELLS] {
    let mut b = [0u8; CELLS];
    for (i, c) in s.bytes().enumerate() {
        b[i] = c - b'a';
    }
    b
}

fn words_of(found: &[boggle_core::Found]) -> HashSet<String> {
    found.iter().map(|f| f.word.clone()).collect()
}

#[test]
fn dawg_membership_is_exact() {
    let words = ["cat", "cats", "catch", "dog", "dogs", "do", "quiet", "qat"];
    let mut trie = Trie::new();
    for w in words {
        trie.insert(&encode_word(w).unwrap());
    }
    let dawg = Dawg::from_trie(&trie);

    for w in words {
        assert!(dawg.contains(&encode_word(w).unwrap()), "missing {w}");
    }
    // Prefixes and near-misses must not be reported as words.
    for w in ["ca", "catc", "cath", "dogss", "qui", "z", "quie"] {
        assert!(!dawg.contains(&encode_word(w).unwrap()), "false positive {w}");
    }
}

#[test]
fn suffix_merging_actually_shares() {
    // These four words share the "ing" tail, which should collapse to one run.
    let mut split = Trie::new();
    for w in ["walking", "talking", "balking", "chalking"] {
        split.insert(&encode_word(w).unwrap());
    }
    let merged = Dawg::from_trie(&split);

    // 4 words, 8+7+7+8 = 30 letters; a plain trie keeps ~27 nodes after the
    // shared prefixes. Merging the shared suffix must come in well under that.
    assert!(
        merged.edge_count() < split.node_count(),
        "dawg {} edges vs trie {} nodes - no sharing happened",
        merged.edge_count(),
        split.node_count()
    );
}

#[test]
fn blob_round_trips() {
    let (dawg, words) = dict(&["cat", "cats", "catch", "quiet"]);
    let bytes = dawg.to_bytes();
    let back = Dawg::from_bytes(&bytes).unwrap();
    for w in &words {
        assert!(back.contains(&encode_word(w).unwrap()), "lost {w} in round-trip");
    }
    assert_eq!(back.root(), dawg.root());
    assert_eq!(back.edge_count(), dawg.edge_count());
}

#[test]
fn blob_rejects_garbage() {
    assert!(Dawg::from_bytes(b"").is_err());
    assert!(Dawg::from_bytes(b"NOPE____________________").is_err());
    let (dawg, _) = dict(&["cat"]);
    let mut bytes = dawg.to_bytes();
    bytes.truncate(bytes.len() - 4);
    assert!(Dawg::from_bytes(&bytes).is_err(), "truncated blob accepted");
}

#[test]
fn finds_a_simple_word() {
    let (dawg, _) = dict(&["cat", "cats", "act", "zzz"]);
    // c a . .   -- a 2x2 block, so cat / cats / act are all adjacent walks
    // t s . .
    let found = solve_str(&dawg, "caxxtsxxxxxxxxxx", QMode::Both, 3).unwrap();
    let w = words_of(&found);
    assert!(w.contains("cat"), "got {w:?}");
    assert!(w.contains("cats"), "got {w:?}");
    assert!(w.contains("act"), "got {w:?}");
    assert!(!w.contains("zzz"));
}

#[test]
fn path_is_adjacent_and_simple() {
    let (dawg, _) = dict(&["cats", "catch"]);
    let found = solve_str(&dawg, "caxxtsxxxxxxxxxx", QMode::Both, 3).unwrap();
    for f in &found {
        let mut seen = HashSet::new();
        for &c in &f.path {
            assert!(seen.insert(c), "{}: revisited cell {c}", f.word);
        }
        for pair in f.path.windows(2) {
            let (a, b) = (pair[0] as i32, pair[1] as i32);
            let (ax, ay) = (a % SIZE as i32, a / SIZE as i32);
            let (bx, by) = (b % SIZE as i32, b / SIZE as i32);
            assert!(
                (ax - bx).abs() <= 1 && (ay - by).abs() <= 1 && a != b,
                "{}: {a} -> {b} is not adjacent",
                f.word
            );
        }
    }
}

#[test]
fn min_length_filters_on_word_not_path() {
    let (dawg, _) = dict(&["qi", "qis"]);
    // A single `q` cell spells "qi" over two cells; with min_len 3 it is out.
    let found = solve_str(&dawg, "qisxxxxxxxxxxxxx", QMode::Both, 3).unwrap();
    assert!(!words_of(&found).contains("qi"));
    assert!(words_of(&found).contains("qis"));
}

// ---- Q / Qu ----

#[test]
fn qu_cell_spells_two_letters_from_one_cell() {
    let (dawg, _) = dict(&["quiet"]);
    // No `u` anywhere on the board: only the Qu reading can find "quiet".
    let found = solve_str(&dawg, "qietxxxxxxxxxxxx", QMode::Both, 3).unwrap();
    let f = found.iter().find(|f| f.word == "quiet").expect("quiet not found");
    assert_eq!(f.word.len(), 5);
    assert_eq!(f.path.len(), 4, "a Qu cell must consume only one cell");
    assert_eq!(f.score, 2, "scoring keys off word length, not path length");
}

#[test]
fn plain_q_still_works() {
    let (dawg, _) = dict(&["qat"]);
    let found = solve_str(&dawg, "qatxxxxxxxxxxxxx", QMode::Both, 3).unwrap();
    assert!(words_of(&found).contains("qat"));
}

#[test]
fn both_mode_is_the_union_of_the_other_two() {
    let (dawg, _) = dict(&["qat", "quiet", "quit"]);
    // q a . .
    // i t . .   qat  = q0 -> a1 -> t5
    // e . . .   quiet = q0("qu") -> i4 -> e8 -> t5
    let b = board("qaxxitxxexxxxxxx");
    let both = words_of(&solve(&dawg, &b, QMode::Both, 3));
    let qu_only = words_of(&solve(&dawg, &b, QMode::QuOnly, 3));
    let plain = words_of(&solve(&dawg, &b, QMode::PlainOnly, 3));

    assert_eq!(both, qu_only.union(&plain).cloned().collect::<HashSet<_>>());
    assert!(qu_only.contains("quiet"), "qu-only should find quiet");
    assert!(!qu_only.contains("qat"), "qu-only must not find qat: {qu_only:?}");
    assert!(plain.contains("qat"), "plain should find qat");
    assert!(!plain.contains("quiet"), "plain must not find quiet: {plain:?}");
}

#[test]
fn qu_never_invents_words() {
    // "qx" is not a prefix of anything, so the Qu branch must not fire.
    let (dawg, _) = dict(&["quiet", "xylophone"]);
    let found = solve_str(&dawg, "qxxxxxxxxxxxxxxx", QMode::Both, 3).unwrap();
    assert!(found.is_empty(), "invented {:?}", words_of(&found));
}

// ---- the real check ----

/// Enumerate every simple path on the board independently of the DAWG, spell
/// out what each path can say under the Q rules, and look the result up in a
/// plain `HashSet`. Compared against the solver, restricted to the same path
/// length so the two agree on scope.
#[test]
fn matches_brute_force() {
    const MAX_CELLS: usize = 7;

    let words = [
        "cat", "cats", "act", "acts", "tacs", "scat", "cast", "caste", "taces", "quiet",
        "quite", "qat", "qats", "sect", "sec", "set", "sat", "ate", "eat", "eats", "east",
        "tea", "teas", "seat", "case", "aces", "ace", "cate", "etas", "quits", "quit", "suit",
    ];
    let (dawg, dict_set) = dict(&words);

    for b in [
        board("catsequitaetcs"),
        board("qietacstuaecst"),
        board("abcdefghijklmnop"),
        board("qqqqqqqqqqqqqqqq"),
        board("catsacstquietaq"),
    ]
    .iter()
    .map(|b| {
        let mut f = [0u8; CELLS];
        f.copy_from_slice(&b[..CELLS]);
        f
    }) {
        let mut expected: HashSet<String> = HashSet::new();
        let mut word = Vec::new();
        for start in 0..CELLS {
            walk(&b, start, 1u16 << start, &mut word, &mut expected, &dict_set, MAX_CELLS, 1);
        }

        let actual: HashSet<String> = solve(&dawg, &b, QMode::Both, 3)
            .into_iter()
            .filter(|f| f.path.len() <= MAX_CELLS)
            .map(|f| f.word)
            .collect();

        assert_eq!(
            actual, expected,
            "board {:?}\n  solver-only: {:?}\n  brute-only: {:?}",
            decode_word(&b),
            actual.difference(&expected).collect::<Vec<_>>(),
            expected.difference(&actual).collect::<Vec<_>>()
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn walk(
    b: &[u8; CELLS],
    cell: usize,
    visited: u16,
    word: &mut Vec<u8>,
    out: &mut HashSet<String>,
    dict_set: &HashSet<String>,
    max_cells: usize,
    depth: usize,
) {
    let c = b[cell];
    // Each reading of this cell: the bare letter, plus "qu" when it is a q.
    let readings: &[&[u8]] = if c == Q { &[&[Q], &[Q, U]] } else { &[&[c]] };

    for r in readings {
        let before = word.len();
        word.extend_from_slice(r);
        if word.len() >= 3 {
            let s = decode_word(word);
            if dict_set.contains(&s) {
                out.insert(s);
            }
        }
        if depth < max_cells {
            for next in 0..CELLS {
                if visited & (1 << next) != 0 {
                    continue;
                }
                let (ax, ay) = ((cell % SIZE) as i32, (cell / SIZE) as i32);
                let (bx, by) = ((next % SIZE) as i32, (next / SIZE) as i32);
                if (ax - bx).abs() <= 1 && (ay - by).abs() <= 1 {
                    walk(b, next, visited | (1 << next), word, out, dict_set, max_cells, depth + 1);
                }
            }
        }
        word.truncate(before);
    }
}
