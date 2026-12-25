#!/usr/bin/env bash
set -euo pipefail

repo_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$repo_dir"

cargo test
cargo build --release --target wasm32-unknown-unknown
mkdir -p packed
CARGO_TARGET_DIR="$repo_dir/target/packer" cargo run --quiet --manifest-path packer/Cargo.toml -- \
  target/wasm32-unknown-unknown/release/timestamp_helper.wasm packed/timestamp-helper.wasm
printf 'Built %s\n' "$repo_dir/packed/timestamp-helper.wasm"
