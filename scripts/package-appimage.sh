#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    echo "Usage: $0 OUTPUT_APPIMAGE" >&2
    exit 2
fi
case "$(uname -sm)" in
    'Linux x86_64') ;;
    *) echo "This Tonwerft AppImage targets Linux x86-64." >&2; exit 2 ;;
esac

output="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
cd "$(dirname "$0")/.."
target_dir=${CARGO_TARGET_DIR:-target}
cargo build --locked --release --bin tonwerft --target-dir "$target_dir"
desktop-file-validate assets/appimage/tonwerft.desktop

staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
appdir="$staging/Tonwerft.AppDir"
install -Dm755 "$target_dir/release/tonwerft" "$appdir/usr/bin/tonwerft"
ln -s usr/bin/tonwerft "$appdir/AppRun"
install -Dm644 assets/appimage/tonwerft.desktop "$appdir/tonwerft.desktop"
install -Dm644 assets/appimage/tonwerft.svg "$appdir/tonwerft.svg"
install -Dm644 docs/LINUX-PREVIEW.md "$appdir/usr/share/doc/tonwerft/README.md"
install -Dm644 src/presentation/fonts/NotoSans-OFL.txt "$appdir/usr/share/licenses/tonwerft/NotoSans-OFL.txt"

get_tool() {
    curl --fail --location --silent --show-error --retry 3 --output "$1" "$2"
    printf '%s  %s\n' "$3" "$1" | sha256sum --check --status
}

packager="$staging/appimagetool"
runtime="$staging/runtime-x86_64"
get_tool "$packager" \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
get_tool "$runtime" \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$packager"
(
    cd "$staging"
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$packager" --runtime-file "$runtime" "$appdir" "$output"
    "$output" --appimage-extract >/dev/null
    test -x squashfs-root/AppRun
    cmp "$appdir/usr/bin/tonwerft" squashfs-root/usr/bin/tonwerft
)
printf '%s\n' "$output"
