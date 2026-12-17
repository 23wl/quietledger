#!/usr/bin/env bash
# Build a Linux x86_64 AppImage for QuietLedger.
# Run from anywhere after: cargo build --release --locked   (in desktop/)
# Output: target/appimage/QuietLedger-<version>-x86_64.AppImage
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
OUT_DIR="target/appimage"
APPDIR="$OUT_DIR/QuietLedger.AppDir"
OUT="$OUT_DIR/QuietLedger-${VERSION}-x86_64.AppImage"
TOOL="${TMPDIR:-/tmp}/appimagetool-x86_64.AppImage"

if [ ! -x "target/release/quietledger" ]; then
  echo "target/release/quietledger not found. Run: cargo build --release --locked" >&2
  exit 1
fi

rm -rf "$APPDIR" "$OUT"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/128x128/apps"

cp target/release/quietledger "$APPDIR/usr/bin/quietledger"
chmod 755 "$APPDIR/usr/bin/quietledger"
cp packaging/quietledger.desktop "$APPDIR/quietledger.desktop"
cp packaging/quietledger.desktop "$APPDIR/usr/share/applications/quietledger.desktop"
cp assets/icon.png "$APPDIR/quietledger.png"
cp assets/icon.png "$APPDIR/.DirIcon"
cp assets/icon.png "$APPDIR/usr/share/icons/hicolor/128x128/apps/quietledger.png"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/quietledger" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

if [ ! -x "$TOOL" ]; then
  curl -sSL -o "$TOOL" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x "$TOOL"
fi

# --appimage-extract-and-run works without FUSE (for example on CI runners).
ARCH=x86_64 "$TOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$OUT"
echo "Built $OUT"
