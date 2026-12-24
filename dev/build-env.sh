#!/bin/sh
# Prints the environment for faster local builds with the tools installed here; nothing is installed or
# changed. Use it for the whole shell, so plain cargo and dev/check.py build alike (rustflags that differ
# between two builds rebuild everything):
#
#   eval "$(dev/build-env.sh)"
#
# - sccache, when installed: one compiler cache for every checkout and worktree.
# - mold (or wild) with clang, when installed, on x86_64 Linux: links faster than rustc's own lld (the
#   default since Rust 1.90, already fast). Set through the target's rustflags, which Cargo joins with
#   .cargo/config.toml's (pack-relative-relocs stays); RUSTFLAGS would replace them.
# - Several worktrees can share one target folder (CARGO_TARGET_DIR): dependencies build once, but two
#   builds at the same time wait for each other.
set -eu

have() { command -v "$1" >/dev/null 2>&1; }

if [ -z "${RUSTC_WRAPPER:-}" ] && have sccache; then
    echo "export RUSTC_WRAPPER=sccache"
else
    echo "# sccache: ${RUSTC_WRAPPER:-not installed} (a compiler cache shared by every checkout)"
fi

linker=""
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] && have clang; then
    for candidate in mold wild; do
        if have "$candidate"; then
            linker=$candidate
            break
        fi
    done
fi
if [ -n "${RUSTFLAGS:-}" ]; then
    echo "# RUSTFLAGS is set, so .cargo/config.toml's rustflags are ignored: unset it to keep them"
elif [ -n "$linker" ]; then
    echo "export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=\"-C linker=clang -C link-arg=-fuse-ld=$linker\""
else
    echo "# Linker: rustc's own lld (install mold and clang for a faster one)"
fi

if [ -z "${CARGO_TARGET_DIR:-}" ]; then
    echo "# Worktrees can share dependencies: export CARGO_TARGET_DIR=\$HOME/.cache/streamerz-target"
fi
