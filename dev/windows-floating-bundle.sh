#!/usr/bin/env bash
# The floating windows' check for a Windows computer, in one folder: target/windows-floating. See docs/TESTING.md.
# Needs cargo-xwin. HEAVY is a command to run the build with, when several share this computer.
set -euo pipefail
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-target/xwin}
out=target/windows-floating
build() { ${HEAVY:-} cargo xwin build --locked --profile fast --target x86_64-pc-windows-msvc --target-dir "$target" "$@"; }
build -p streamerz-floating --example floating --features streamerz-floating/test-support
build --features dev-ui
made=$target/x86_64-pc-windows-msvc/fast
rm -rf "$out"
mkdir -p "$out/assets"
cp "$made/examples/floating.exe" "$made/Streamerz.exe" "$out"
cp -r assets/{badges,fonts,icons} "$out/assets"
cp dev/{windows-floating.py,windows-floating-app.py,floating.py,floating_pages.py,harness.py} "$out"
cat > "$out/README.txt" <<'TEXT'
Use Windows 11 with WebView2 and Python 3.10 or newer. On a clear main screen, run this in the extracted folder.

    python -X utf8 windows-floating.py floating.exe --app Streamerz.exe --out pictures

Leave the mouse and keyboard alone until it says Done (about three minutes). The check uses a temporary profile and
PowerShell to stop and restart only its own WebView2 processes. Send back the pictures folder. It includes result.txt
and the app log. One offline error is expected when the local test server is temporarily unavailable.
TEXT
echo "$out"
