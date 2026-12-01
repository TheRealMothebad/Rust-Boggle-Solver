#!/usr/bin/env bash
# Rebuilds the two generated files the static site needs, into the repo root.
# The root is the site root so that GitHub Pages can serve the repo directly.
#
#   ./build.sh  &&  python3 -m http.server 8765
set -euo pipefail

WORDS="${1:-data/words.txt}"

echo "==> building dictionary blob from $WORDS"
cargo run --release -q -p boggle-build -- "$WORDS" dawg.bin

echo
echo "==> building wasm"
cargo build --release -q -p boggle-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/boggle_wasm.wasm boggle.wasm
echo "    boggle.wasm  $(du -h boggle.wasm | cut -f1)"

echo
echo "==> published files"
du -ch index.html boggle.wasm dawg.bin | tail -1
