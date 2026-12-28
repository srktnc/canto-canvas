#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
cargo build --release --locked --example render_sweep
out="comparisons/render/p$1.csv"
for i in 1 2 3; do
  "${CARGO_TARGET_DIR:-target}/release/examples/render_sweep" > "$out.$i"
done
awk 'FNR==1 && NR>1 {next} {print}' "$out.1" "$out.2" "$out.3" > "$out"
rm "$out.1" "$out.2" "$out.3"
head -7 "$out"
