//! Turns a newline-delimited word list into a minimized DAWG blob.
//!
//! Run once at build time; the resulting `.bin` is what ships to the browser.
//!
//!     cargo run --release -p boggle-build -- data/words.txt web/dawg.bin

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use boggle_core::{encode_word, solver::CELLS, Dawg, Trie};

/// A 4x4 board has 16 cells, and a `q` cell can spell two letters, so nothing
/// longer than this is reachable however the board is arranged.
const MAX_REACHABLE: usize = CELLS * 2;
const MIN_LEN: usize = 3;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (input, output) = match args.len() {
        3 => (args[1].clone(), args[2].clone()),
        _ => {
            eprintln!("usage: boggle-build <word-list.txt> <out.bin>");
            return ExitCode::FAILURE;
        }
    };

    match build(Path::new(&input), Path::new(&output)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn build(input: &Path, output: &Path) -> Result<(), String> {
    let file = fs::File::open(input).map_err(|e| format!("{}: {e}", input.display()))?;

    let t0 = Instant::now();
    let mut trie = Trie::new();
    let mut kept: Vec<Vec<u8>> = Vec::new();
    let mut skipped_short = 0usize;
    let mut skipped_long = 0usize;
    let mut skipped_charset = 0usize;

    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| format!("read error: {e}"))?;
        let word = line.trim();
        if word.is_empty() {
            continue;
        }
        if word.len() < MIN_LEN {
            skipped_short += 1;
            continue;
        }
        if word.len() > MAX_REACHABLE {
            skipped_long += 1;
            continue;
        }
        match encode_word(word) {
            None => skipped_charset += 1,
            Some(letters) => {
                trie.insert(&letters);
                kept.push(letters);
            }
        }
    }

    let trie_nodes = trie.node_count();
    let words = trie.word_count();
    println!("read {} words in {:.2?}", words, t0.elapsed());
    println!(
        "  skipped: {skipped_short} too short (<{MIN_LEN}), \
         {skipped_long} unreachable (>{MAX_REACHABLE}), {skipped_charset} non-alphabetic"
    );
    println!("  trie nodes: {trie_nodes}");

    let t1 = Instant::now();
    let dawg = Dawg::from_trie(&trie);
    println!("minimized in {:.2?}", t1.elapsed());
    println!(
        "  dawg edges: {} ({:.1}x fewer records than the trie)",
        dawg.edge_count(),
        trie_nodes as f64 / dawg.edge_count() as f64
    );

    // The blob is useless if it lost a word, so check every one of them.
    let t2 = Instant::now();
    for w in &kept {
        if !dawg.contains(w) {
            return Err(format!(
                "verification failed: '{}' is missing from the dawg",
                boggle_core::decode_word(w)
            ));
        }
    }
    println!(
        "verified all {} entries ({} unique) round-trip in {:.2?}",
        kept.len(),
        words,
        t2.elapsed()
    );

    let bytes = dawg.to_bytes();
    let reloaded = Dawg::from_bytes(&bytes).map_err(|e| format!("blob failed to reload: {e}"))?;
    if reloaded.edge_count() != dawg.edge_count() || reloaded.root() != dawg.root() {
        return Err("blob round-trip mismatch".into());
    }

    if let Some(dir) = output.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(output, &bytes).map_err(|e| format!("{}: {e}", output.display()))?;

    println!(
        "wrote {} ({:.1} KiB, {:.2} bytes/word)",
        output.display(),
        bytes.len() as f64 / 1024.0,
        bytes.len() as f64 / words as f64
    );
    Ok(())
}
