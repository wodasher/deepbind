#!/bin/sh
# Deepbind build script for Linux: lints, tests, the release build and the
# download archive in dist/.
# Skip the checks and only build:   ./build.sh --release-only
set -eu
cd "$(dirname "$0")"

# Keep local folder names out of the embedded source paths.
export RUSTFLAGS="--remap-path-prefix=$PWD=deepbind --remap-path-prefix=$HOME=~"

if [ "${1:-}" != "--release-only" ]; then
    cargo clippy --all-targets -- -D warnings
    cargo test
fi
cargo build --release
packaging/linux/package.sh
