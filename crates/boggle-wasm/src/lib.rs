//! Raw WebAssembly shim over `boggle-core`.
//!
//! Deliberately avoids wasm-bindgen: the whole interface is a few `extern "C"`
//! functions passing pointers and lengths, so the build needs nothing beyond
//! `rustup target add wasm32-unknown-unknown` and the JS glue is short enough
//! to read in one sitting.
//!
//! Lifecycle from JS:
//!
//! 1. `alloc(n)` -> write the blob into linear memory at that pointer
//! 2. `load_dawg(ptr, n)` -> returns the edge count, or 0 if the blob is bad
//! 3. `alloc(16)` -> write the board letters
//! 4. `solve(ptr, qmode, min_len)` -> pointer to UTF-8 JSON; `result_len()` for its length

use std::cell::RefCell;

use boggle_core::solver::{solve_str, CELLS};
use boggle_core::{Dawg, QMode};

thread_local! {
    static DAWG: RefCell<Option<Dawg>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Reserve `len` bytes for JS to write into.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Release a buffer obtained from [`alloc`].
///
/// # Safety
/// `ptr`/`len` must come from a previous `alloc(len)` that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// Parse and install the DAWG blob. Returns its edge count, or 0 on failure.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn load_dawg(ptr: *const u8, len: usize) -> u32 {
    let bytes = std::slice::from_raw_parts(ptr, len);
    match Dawg::from_bytes(bytes) {
        Ok(d) => {
            let edges = d.edge_count() as u32;
            DAWG.with(|cell| *cell.borrow_mut() = Some(d));
            edges
        }
        Err(_) => 0,
    }
}

/// Number of words in the loaded dictionary, or 0 if none is loaded.
#[no_mangle]
pub extern "C" fn word_count() -> u32 {
    DAWG.with(|cell| cell.borrow().as_ref().map_or(0, |d| d.word_count()))
}

/// Solve a board of exactly [`CELLS`] ASCII letters.
///
/// `qmode`: 0 = both readings of a `q` cell, 1 = always `qu`, 2 = always plain `q`.
///
/// Returns a pointer to UTF-8 JSON, whose length is [`result_len`]. The buffer
/// is owned by the module and stays valid until the next `solve` call.
///
/// # Safety
/// `board` must point to [`CELLS`] readable bytes.
#[no_mangle]
pub unsafe extern "C" fn solve(board: *const u8, qmode: u32, min_len: u32) -> *const u8 {
    let letters = std::slice::from_raw_parts(board, CELLS);
    let q = match qmode {
        1 => QMode::QuOnly,
        2 => QMode::PlainOnly,
        _ => QMode::Both,
    };

    let json = match std::str::from_utf8(letters) {
        Err(_) => error_json("board is not valid UTF-8"),
        Ok(s) => DAWG.with(|cell| match cell.borrow().as_ref() {
            None => error_json("no dictionary loaded"),
            Some(dawg) => match solve_str(dawg, s, q, min_len as usize) {
                Err(e) => error_json(&e),
                Ok(found) => {
                    // Words are `[a-z]` only, so no JSON escaping is needed.
                    let mut out = String::with_capacity(found.len() * 48 + 2);
                    out.push('[');
                    for (i, f) in found.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str("{\"w\":\"");
                        out.push_str(&f.word);
                        out.push_str("\",\"s\":");
                        out.push_str(&f.score.to_string());
                        out.push_str(",\"p\":[");
                        for (j, c) in f.path.iter().enumerate() {
                            if j > 0 {
                                out.push(',');
                            }
                            out.push_str(&c.to_string());
                        }
                        out.push_str("]}");
                    }
                    out.push(']');
                    out
                }
            },
        }),
    };

    OUT.with(|cell| {
        let mut buf = cell.borrow_mut();
        *buf = json.into_bytes();
        buf.as_ptr()
    })
}

/// Byte length of the buffer returned by the last [`solve`].
#[no_mangle]
pub extern "C" fn result_len() -> usize {
    OUT.with(|cell| cell.borrow().len())
}

fn error_json(msg: &str) -> String {
    let clean: String = msg.chars().filter(|c| *c != '"' && *c != '\\').collect();
    format!("{{\"error\":\"{clean}\"}}")
}
