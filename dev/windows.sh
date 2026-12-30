#!/usr/bin/env bash
# Builds Streamerz.exe on Linux (x86_64-pc-windows-msvc, static MSVC runtime, the `fast` profile: a release
# build needs Windows' own shader compiler), with cargo-xwin (Microsoft's CRT and SDK, downloaded once to ~/.cache/cargo-xwin).
# Then, with an argument, runs it under Wine: `dev/windows.sh scenarios`, `smoke`, `live` (the OS paths,
# see dev/windows-live.py) or `tests` (the unit tests, built for Windows).
#
#   cargo install cargo-xwin --locked     # once; needs clang-cl, lld-link, llvm-rc
set -euo pipefail
cd "$(dirname "$0")/.."
export XWIN_ACCEPT_LICENSE=1
target=x86_64-pc-windows-msvc
dir=${STREAMERZ_WIN_TARGET:-target/xwin}
exe=$dir/$target/fast/Streamerz.exe

cargo fetch --locked

# The smoke drives the app through the dev instrumentation, so it is built with it.
features=()
[ "${1:-}" = smoke ] && features=(--features dev-ui)
cargo xwin build --profile fast --locked --bin Streamerz --target "$target" --target-dir "$dir" "${features[@]}"
echo "built $exe"

case "${1:-}" in
  tests)
    # The unit tests as a Windows exe, in a prefix of their own (they write to the registry).
    t=$(cargo xwin test --profile fast --locked --no-run --bin Streamerz --target "$target" --target-dir "$dir" 2>&1 \
      | tee /dev/stderr | sed -n 's/.*Executable.*(\(.*\.exe\)).*/\1/p' | tail -1)
    mkdir -p /tmp/szwinetest
    # Not run by cargo, so it needs the stack .cargo/config.toml gives the tests.
    RUST_MIN_STACK=8388608 WINEPREFIX=/tmp/szwinetest WINEDEBUG=-all wine "$t" --test-threads=4 ;;
  live)
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY_SMOKE:-:99}" WINEPREFIX="${WINEPREFIX:-/tmp/szwine}" python3 -P dev/windows-live.py "$exe" ;;
  scenarios)
    # Wine prints its own noise on stderr; the scenario report is on stdout.
    WINEDEBUG=-all wine "$exe" --scenario tests/scenarios 2>/dev/null ;;
  smoke)
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY_SMOKE:-:99}" WINEDEBUG=-all python3 -P dev/ui-smoke.py "$exe" --wine ;;
  "") ;;
  *) echo "unknown: $1 (scenarios, smoke, live or tests)"; exit 2 ;;
esac
