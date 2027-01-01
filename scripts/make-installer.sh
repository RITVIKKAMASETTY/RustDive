#!/bin/bash
# Builds the desktop app and puts it in target/release/RustDive.dmg.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd desktop && npm install --no-fund --no-audit && npx tauri build)

app=target/release/bundle/macos/RustDive.app
codesign --verify --deep --strict "$app"

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cp -R "$app" "$folder/"
# So the app can be dragged onto it.
ln -s /Applications "$folder/Applications"
hdiutil create -quiet -ov -volname RustDive -srcfolder "$folder" -format UDZO target/release/RustDive.dmg

echo "Made target/release/RustDive.dmg"
