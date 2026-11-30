#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# One gate for local development and CI; every failed step stops the pipeline.
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --no-default-features --test headless_playback
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
cargo build --locked --workspace --all-targets --all-features
