#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cargo build --release --locked --jobs "${JOBS:-2}" --manifest-path "$here/Cargo.toml"
mkdir -p "$here/../vendor"
cp "${CARGO_TARGET_DIR:-$here/target}/release/libabb_remote_bridge.a" "$here/../vendor/"
