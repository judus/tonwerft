#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    echo "Usage: $0 OUTPUT_ARCHIVE" >&2
    exit 2
fi
case "$(uname -sm)" in
    'Linux x86_64') ;;
    *) echo "The Tonwerft Linux preview targets x86-64." >&2; exit 2 ;;
esac

archive="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
cd "$(dirname "$0")/.."
target_dir=${CARGO_TARGET_DIR:-target}
cargo build --locked --release --bin tonwerft --target-dir "$target_dir"
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
mkdir "$staging/Tonwerft"
install -m 755 "$target_dir/release/tonwerft" "$staging/Tonwerft/tonwerft"
install -m 644 docs/LINUX-PREVIEW.md "$staging/Tonwerft/README.md"
tar -C "$staging" -czf "$archive" Tonwerft
printf '%s\n' "$archive"
