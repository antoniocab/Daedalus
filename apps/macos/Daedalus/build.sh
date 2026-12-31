#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
export CARGO_NET_OFFLINE=true
cargo build --locked --release -p legion-host
(cd apps/desktop && npm run build)
app=${DAEDALUS_APP:-target/Daedalus.app}
contents=$app/Contents
res=$contents/Resources
mkdir -p "$contents/MacOS" "$contents/Helpers" "$res/ui"
swiftc -module-cache-path "$PWD/target/swift-cache" apps/macos/Daedalus/ClockProfile.swift apps/macos/Clock/main.swift -o "$contents/Helpers/Clock"
swiftc -D BROKEN_CLOCK -module-cache-path "$PWD/target/swift-cache" apps/macos/Daedalus/ClockProfile.swift apps/macos/Clock/main.swift -o "$contents/Helpers/ClockOriginal"
codesign --force --sign - "$contents/Helpers/ClockOriginal"
codesign --force --sign - "$contents/Helpers/Clock"
cp target/release/legion-host "$contents/Helpers/"
sed "s/DAEDALUS_STYLE_NONCE/$(uuidgen)/g" apps/desktop/index.html > "$res/ui/index.html"
cp apps/desktop/mark.png apps/desktop/mark-inline.png target/desktop/main.css target/desktop/main.js "$res/ui/"
cp apps/desktop/smoke.js "$res/"
swiftc -module-cache-path "$PWD/target/swift-cache" apps/macos/Shared/Session.swift apps/macos/Daedalus/*.swift -o "$contents/MacOS/Daedalus"
icons=target/Daedalus.iconset
mkdir -p "$icons"
for n in 16 32 128 256 512; do
    sips -z "$n" "$n" apps/desktop/mark.png --out "$icons/icon_${n}x${n}.png" >/dev/null
    sips -z "$((n*2))" "$((n*2))" apps/desktop/mark.png --out "$icons/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$res/Daedalus.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Daedalus</string>
<key>CFBundleIdentifier</key><string>local.daedalus.desktop</string>
<key>CFBundleName</key><string>Daedalus</string>
<key>CFBundleIconFile</key><string>Daedalus.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$contents/Helpers/legion-host"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
