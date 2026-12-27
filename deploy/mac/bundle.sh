#!/bin/bash
# Baut Farmeramania.app für macOS und packt sie als dist/Farmeramania.dmg und dist/Farmeramania-macOS.zip.
# Läuft komplett lokal (offline-Spiel); der Online-Teil ist aus, bis FARM_ONLINE=1 gesetzt wird.
#   deploy/mac/bundle.sh             -> nur für diesen Mac (arm64 oder x86_64)
#   UNIVERSAL=1 deploy/mac/bundle.sh -> Apple Silicon + Intel (braucht: rustup target add x86_64-apple-darwin aarch64-apple-darwin)
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=dist/Farmeramania.app
rm -rf "$APP" dist/Farmeramania-macOS.zip dist/Farmeramania.dmg
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

if [ "${UNIVERSAL:-0}" = 1 ]; then
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p farm-client --target "$t"
  done
  lipo -create -output "$APP/Contents/MacOS/Farmeramania" \
    target/aarch64-apple-darwin/release/farm-client target/x86_64-apple-darwin/release/farm-client
else
  MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p farm-client
  cp target/release/farm-client "$APP/Contents/MacOS/Farmeramania"
fi

# Symbol: größtes PNG aus dem Windows-Symbol ziehen und in .icns umwandeln
ICONSET=$(mktemp -d)/Farmeramania.iconset
mkdir -p "$ICONSET"
/usr/bin/python3 - crates/farm-client/windows/icon.ico "$ICONSET/src.png" <<'PY'
import struct, sys
data = open(sys.argv[1], 'rb').read()
n = struct.unpack_from('<HHH', data)[2]
best = max((struct.unpack_from('<BBBBHHII', data, 6 + 16 * i) for i in range(n)), key=lambda e: (e[0] or 256))
open(sys.argv[2], 'wb').write(data[best[7]:best[7] + best[6]])
PY
for s in 16 32 128 256 512; do
  sips -z $s $s "$ICONSET/src.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$ICONSET/src.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
rm "$ICONSET/src.png"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Farmeramania.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Farmeramania</string>
  <key>CFBundleDisplayName</key><string>Farmeramania</string>
  <key>CFBundleIdentifier</key><string>de.farmeramania.client</string>
  <key>CFBundleExecutable</key><string>Farmeramania</string>
  <key>CFBundleIconFile</key><string>Farmeramania</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.simulation-games</string>
</dict></plist>
PLIST

# Ad-hoc signieren (nicht notarisiert: beim ersten Start Rechtsklick > Öffnen)
codesign --force --deep --sign - "$APP"
cp deploy/mac/LIESMICH.txt dist/LIESMICH-macOS.txt
(cd dist && ditto -c -k --keepParent Farmeramania.app Farmeramania-macOS.zip)

# Abbild zum Installieren: App, Verknüpfung „Programme“ und LIESMICH. Das ZIP ist für die Update-Funktion im Spiel.
ABBILD=$(mktemp -d)
ditto "$APP" "$ABBILD/Farmeramania.app"
ln -s /Applications "$ABBILD/Programme"
cp deploy/mac/LIESMICH.txt "$ABBILD/LIESMICH.txt"
hdiutil create -quiet -volname Farmeramania -srcfolder "$ABBILD" -fs HFS+ -format UDZO -ov dist/Farmeramania.dmg
rm -rf "$ABBILD"
echo "Fertig: dist/Farmeramania.app, dist/Farmeramania.dmg und dist/Farmeramania-macOS.zip (Version $VERSION)"
