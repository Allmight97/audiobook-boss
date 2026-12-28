#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
MACOSX_DEPLOYMENT_TARGET=$(sed -n 's|.*<key>LSMinimumSystemVersion</key><string>\(.*\)</string>.*|\1|p' "$here/../../desktop/Info.plist")
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:?no LSMinimumSystemVersion in Info.plist}"
cargo build --release --locked --jobs "${JOBS:-2}" --manifest-path "$here/Cargo.toml"
mkdir -p "$here/../vendor"
cp "${CARGO_TARGET_DIR:-$here/target}/release/libabb_remote_bridge.a" "$here/../vendor/"
