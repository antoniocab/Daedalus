#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
cargo build -p legion-host --locked --release
contents=target/DaedalusDiagnostic.app/Contents
mkdir -p "$contents/MacOS" "$contents/Helpers"
# Remove the obsolete bundled CLI when updating an existing diagnostic build.
rm -f "$contents/Helpers/legion"
cp target/release/legion-host "$contents/Helpers/"
swiftc apps/macos/Shared/Session.swift apps/macos/Diagnostic/main.swift apps/macos/Diagnostic/Providers.swift -o "$contents/MacOS/DaedalusDiagnostic"
version=$(target/release/legion-host --version)
version=${version##* }
short=${version%%-*}
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>DaedalusDiagnostic</string>
<key>CFBundleIdentifier</key><string>local.daedalus.diagnostic</string>
<key>CFBundleName</key><string>DaedalusDiagnostic</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$short</string>
<key>LegionVersion</key><string>$version</string>
<key>CFBundleVersion</key><string>1</string>
</dict></plist>
PLIST
codesign --force --sign - "$contents/Helpers/legion-host"
codesign --force --sign - "$contents/.."
codesign --verify --deep --strict "$contents/.."
