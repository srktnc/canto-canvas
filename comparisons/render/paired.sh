#!/bin/sh
# Supply the phase 74 checkout, created with git worktree add --detach <path> 3f4a8ae.
set -eu
cd "$(dirname "$0")/../.."
out="$PWD/comparisons/render"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
for tag in before after; do
  dir="$PWD"
  if [ "$tag" = before ]; then dir="$1"; fi
  cargo build --release --locked --manifest-path "$dir/Cargo.toml" --example render_sweep --example tracks --example bench
  for ex in render_sweep tracks bench; do
    cp "$CARGO_TARGET_DIR/release/examples/$ex" "$tmp/$tag-$ex"
  done
done
echo 'round,version,case,p50_us,p95_us' > "$tmp/paired.csv"
for round in 1 2 3 4 5 6; do
  order="before after"
  if [ $((round%2)) = 0 ]; then order="after before"; fi
  for tag in $order; do
    prefix="$round,$tag,"
    "$tmp/$tag-render_sweep" > "$tmp/sweep"
    awk -F, -v p="$prefix" 'NR>1 {print p $1 "," $3 "," $4}' "$tmp/sweep" >> "$tmp/paired.csv"
    "$tmp/$tag-tracks" > "$tmp/tracks"
    awk -v p="$prefix" '{print p "tracks," $(NF-4)*1000 "," $(NF-1)*1000}' "$tmp/tracks" >> "$tmp/paired.csv"
    "$tmp/$tag-bench" > "$tmp/bench"
    awk -v p="$prefix" '/^1000 tiles/{large=1} large && /^Forced/ {print p $4 "," $(NF-1)*1000 "," $NF*1000}' "$tmp/bench" >> "$tmp/paired.csv"
  done
done
mv "$tmp/paired.csv" "$out/paired.csv"
