//! Solve a board natively, against a built blob. Useful for checking the
//! solver without a browser in the loop.
//!
//!     cargo run --release -p boggle-build --example solve -- web/dawg.bin tapsorenilcdmugh

use std::time::Instant;

use boggle_core::{solver::solve_str, Dawg, QMode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: solve <dawg.bin> <16 letters>");
        std::process::exit(1);
    }

    let bytes = std::fs::read(&args[1]).expect("read blob");
    let t0 = Instant::now();
    let dawg = Dawg::from_bytes(&bytes).expect("parse blob");
    let load = t0.elapsed();

    let board = &args[2];
    for (i, row) in board.as_bytes().chunks(4).enumerate() {
        if i == 0 {
            println!();
        }
        println!("    {}", String::from_utf8_lossy(row).to_uppercase().chars()
            .map(|c| format!("{c} ")).collect::<String>());
    }

    let t1 = Instant::now();
    let found = solve_str(&dawg, board, QMode::Both, 3).expect("solve");
    let solved = t1.elapsed();

    let total: u32 = found.iter().map(|f| f.score).sum();
    println!("\n  parsed {} edges in {:.2?}", dawg.edge_count(), load);
    println!("  solved in {:.2?}", solved);
    println!("  {} words, {} points\n", found.len(), total);

    for f in found.iter().take(12) {
        println!(
            "    {:<18} {:>3} pts   path {:?}{}",
            f.word.to_uppercase(),
            f.score,
            f.path,
            if f.path.len() < f.word.len() { "  <- Qu" } else { "" }
        );
    }
    if found.len() > 12 {
        println!("    ... and {} more", found.len() - 12);
    }
}
