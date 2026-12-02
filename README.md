# Boggle Solver

Finds every word on a 4x4 Boggle board. The solver is Rust compiled to
WebAssembly and reads a minimized DAWG, so the whole thing is static files
with no server: a board solves in about 0.5 ms in the browser.

Deploys to https://therealmothebad.github.io/rs_boggle_website/ once GitHub
Pages is pointed at this branch's root.

## Build

Requires the wasm target once: `rustup target add wasm32-unknown-unknown`.

    ./build.sh                      # regenerates dawg.bin and boggle.wasm
    python3 -m http.server 8765     # then open http://127.0.0.1:8765

`build.sh` takes an optional word-list path, defaulting to `data/words.txt`.
Both generated files are committed, because GitHub Pages serves the repository
root directly and there is no build step on its side.

## Layout

| path | role |
| --- | --- |
| `crates/boggle-core` | trie, DAWG minimizer, binary format, solver. No I/O. |
| `crates/boggle-build` | word list to `dawg.bin`; `examples/solve.rs` solves natively |
| `crates/boggle-wasm` | `cdylib` exposing six `extern "C"` functions |
| `index.html` | the page; no dependencies, no build step |
| `src/` | the original server-based implementation, superseded |

`boggle-core` performs no file or network access: it takes a `&[u8]` and
returns results. That is what lets the same solver run natively under
`cargo test` and in the browser.

## Dictionary

137,282 words become a 427,270-node trie, which minimizes to 151,633 edges by
merging structurally identical subtrees, so every word sharing a tail such as
`-ing` or `-ness` stores it once.

    592 KiB on disk, 404 KiB gzipped, 4.42 bytes per word

The blob is an edge list rather than an array of nodes with a child bitmask.
Bitmask descent by `popcount` needs a node's children to be contiguous, which
is incompatible with suffix merging: a shared node would have to neighbour two
different sibling sets at once. Making edges the array elements avoids that,
because what gets shared is a whole run. A node is simply the index where its
run begins. Each edge is one `u32`:

    bits  0..=4   letter, 0..=25 (31 marks the sentinel)
    bit      5    the destination node terminates a word
    bit      6    last edge in this run
    bits  7..=31  destination, as the index of that node's first edge

`is_word` lives on the in-edge rather than the node because minimization only
merges nodes agreeing on it, so every in-edge carries the same value. Index 0
is a sentinel whose letter is 31; a childless node points there and the
ordinary "letter greater than the one we want" early-out rejects it, so no
special case is needed.

Built from `data/words.txt`. The older `umich-word-list.txt` was dropped: it
carries entries with a dropped `u` (`aqatic`, `infreqent`, `sqib`) along with
proper nouns and Latin taxonomy, and lacked the plain-q words that Q support
needs.

## The Q cell

A `q` cell may spell either `q` or `qu`, and both readings are searched. The
branch is in the trie, not the board, so each consumes exactly one cell and
`QUIET` is findable on a board with no `U`. It can never invent a word, since
the `qu` branch is only taken when `u` genuinely follows in the DAWG.

Word length and path length therefore diverge. Scoring and the minimum-length
filter key off the word; the path is what the page traces across the board.
`QUARTO` is six letters over five cells.

## Testing

    cargo test --workspace

The load-bearing test is `matches_brute_force`, which enumerates every simple
path on several boards, including an all-`q` board, spells out each reading and
looks it up in a plain `HashSet`. Comparing that against the DFS means a
pruning bug in the fast path cannot hide.

`boggle-build` also verifies that every input word round-trips through the
finished DAWG before writing it out.

Note that neither covers rendering. Visual regressions need a real browser;
`firefox --headless --screenshot` is enough.

## Credits

Board solver and word-list tooling by John Umbriac: the trie, the depth-first
board search, and the idea of collapsing shared word endings. DAWG
minimization, WebAssembly packaging and the web UI by Claude.
