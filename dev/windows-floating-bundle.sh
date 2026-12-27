#!/usr/bin/env bash
# The floating windows' check for a Windows computer, in one folder: target/windows-floating. See docs/TESTING.md.
# Needs cargo-xwin. HEAVY is a command to run the builds with, when several share this computer.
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
On a clear main screen, with Python 3 and no Streamerz window over it, in this folder:

    python -X utf8 windows-floating.py floating.exe --app Streamerz.exe --out pictures

Leave the mouse and the keyboard alone until it says Done (about three minutes). Then send back the folder "pictures":
result.txt has what passed, and the rest is what it looked like. Everything it keeps goes in a temporary folder.
TEXT
echo "$out"
