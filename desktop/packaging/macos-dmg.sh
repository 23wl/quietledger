#!/usr/bin/env bash
# Build a universal (Apple Silicon + Intel) macOS app and .dmg for QuietLedger.
# Run on macOS with both Rust targets installed:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
# Output: target/dmg/QuietLedger-<version>-universal.dmg
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin

mkdir -p target/universal target/dmg
lipo -create \
  -output target/universal/quietledger \
  target/aarch64-apple-darwin/release/quietledger \
  target/x86_64-apple-darwin/release/quietledger
lipo -info target/universal/quietledger

APP="target/dmg/QuietLedger.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/universal/quietledger "$APP/Contents/MacOS/quietledger"
chmod 755 "$APP/Contents/MacOS/quietledger"
cp assets/icon.png "$APP/Contents/Resources/icon.png"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>QuietLedger</string>
  <key>CFBundleDisplayName</key><string>QuietLedger</string>
  <key>CFBundleIdentifier</key><string>com.quietledger.desktop</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleExecutable</key><string>quietledger</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon.png</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

# Ad-hoc signature so Gatekeeper can report the app cleanly after download.
codesign --force --deep --sign - "$APP" || true

OUT="target/dmg/QuietLedger-${VERSION}-universal.dmg"
rm -f "$OUT"
hdiutil create -volname "QuietLedger" -srcfolder "$APP" -ov -format UDZO "$OUT"
echo "Built $OUT"
