#!/usr/bin/env python3
"""Run local CI checks without publishing or contacting extension stores.

Independent groups run side by side: the Rust workspace, Streamerz-Voice (its own target folder), the
Windows type check (target/xwin) and the script checks. Steps inside a group run in order. Each step's
output goes to target/check/<group>-<n>.log and is printed when the step fails; a table of every
step's time closes the run.

Use --release for Linux packaging and --windows for the MSVC cross-check. --fast leaves out the slow
checks that rarely change: the secret scan of the whole history, cargo audit, and Streamerz-Voice when
nothing under voice/ differs from main. --timing also writes Cargo's build timing reports
(target/cargo-timings). Windows runtime, signing and GitHub artifact reuse still need
their own report. Requires actionlint and cargo-audit on PATH, as well as the build dependencies.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
PRINT = threading.Lock()


def say(text):
    with PRINT:
        print(text, flush=True)


def voice_changed(root):
    """Whether voice/ differs from main (committed or not); True when git can't tell."""
    for base in ("origin/main", "main"):
        found = subprocess.run(["git", "merge-base", "HEAD", base], cwd=root, capture_output=True, text=True)
        if found.returncode == 0 and isinstance(found.stdout, str) and found.stdout.strip():
            diff = subprocess.run(["git", "diff", "--quiet", found.stdout.strip(), "--", "voice"], cwd=root)
            return diff.returncode != 0
    return True


def accelerators():
    """What speeds up this run's builds. Set for the whole shell by dev/build-env.sh, never here: other
    rustflags than plain cargo's would rebuild everything each time the two alternate."""
    flags = " ".join(os.environ.get(k, "") for k in ("RUSTFLAGS", "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS"))
    linker = next((name for name in ("mold", "wild") if f"-fuse-ld={name}" in flags), "rustc's own lld")
    cache = os.environ.get("RUSTC_WRAPPER") or "none"
    hint = "" if cache != "none" or linker != "rustc's own lld" else " (dev/build-env.sh sets up faster ones)"
    return f"Linker: {linker}, compiler cache: {cache}{hint}"


def plan(args, root, python):
    timings = ["--timings"] if args.timing else []
    cargo_test = ["cargo", "test", "--profile", "ci-test", *timings]
    rust = [
        ["cargo", "fmt", "--all", "--check"],
        # The program and its leaf crates; the window's tests need test-support, so they run next.
        [*cargo_test, "--workspace", "--exclude", "streamerz-frontend", "--locked"],
        [*cargo_test, "-p", "streamerz-frontend", "--features", "test-support", "--locked"],
        ["cargo", "clippy", "--profile", "ci-test", *timings, "--workspace", "--all-targets", "--locked",
         "--", "-D", "warnings"],
        ["cargo", "test", "--profile", "ci-test", "--locked", "--", "--ignored", "--list"],
    ]
    if args.release:
        rust += [
            ["cargo", "build", "--release", "--locked"],
            ["target/release/Streamerz", "--scenario", "tests/scenarios"],
            ["sh", "dev/appimage.sh", "dev"],
            ["mkdir", "-p", "dist"],
            ["cp", "Streamerz-linux-x86_64.AppImage", "Streamerz-linux-x86_64.AppImage.zsync", "dist/"],
            ["dev/packages.sh", "dev"],
            ["bash", "dev/check-packages.sh"],
        ]
    voice = [
        ["cargo", "fmt", "--check", "--manifest-path", "voice/Cargo.toml"],
        ["cargo", "test", "--manifest-path", "voice/Cargo.toml", "--locked"],
        ["cargo", "clippy", "--manifest-path", "voice/Cargo.toml", "--all-targets", "--locked", "--", "-D", "warnings"],
    ]
    if args.fast and not voice_changed(root):
        voice = []
    scripts = [
        ["git", "diff", "--check"],
        [python, "-P", "dev/locale.py", "check"],
        ["node", "--test", "dev/tiktok-extension.test.mjs", "dev/moderation-extension.test.mjs"],
        ["node", "--test", "dev/stream-check.test.mjs"],
        ["node", "--test", "dev/overlays-client.test.mjs", "dev/overlays-examples.test.mjs"],
        ["node", "dev/test-subathon-overlay.cjs"],
        [python, "-P", "-m", "unittest", "discover", "-s", "dev", "-p", "test_*.py"],
        [python, "-P", "dev/scan_secrets.py"],
        ["actionlint"],
        [python, "-P", "dev/package-extensions.py"],
    ]
    if not args.fast:
        scripts += [[python, "-P", "dev/scan_secrets.py", "--history"], ["cargo", "audit"]]
    groups = {"rust": rust, "voice": voice, "scripts": scripts}
    if args.windows:
        groups["windows"] = [
            ["cargo", "xwin", "check", "--locked", "--workspace", "--tests", "--target", "x86_64-pc-windows-msvc",
             "--target-dir", "target/xwin"]
        ]
    return {name: steps for name, steps in groups.items() if steps}


def run_group(name, steps, root, logs, results):
    """Run one group's steps in order; a failed step doesn't stop the ones after it."""
    for n, command in enumerate(steps, 1):
        label = " ".join(command)
        log = logs / f"{name}-{n}.log"
        say(f"[{name}] start: {label}")
        start = time.monotonic()
        try:
            with open(log, "w", encoding="utf-8") as out:
                passed = subprocess.run(command, cwd=root, stdout=out, stderr=subprocess.STDOUT).returncode == 0
        except OSError as error:
            log.write_text(f"{error}\n", encoding="utf-8")
            passed = False
        took = time.monotonic() - start
        results.append((name, label, passed, took, log))
        if passed:
            say(f"[{name}] passed in {took:.1f} s: {label}")
        else:
            tail = log.read_text(encoding="utf-8", errors="replace").splitlines()[-40:] if log.exists() else []
            say("\n".join([f"[{name}] FAILED in {took:.1f} s: {label} (full log: {log})", *tail]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--release", action="store_true", help="Build and package the Linux release")
    parser.add_argument("--windows", action="store_true", help="Type-check Windows with cargo-xwin")
    parser.add_argument("--fast", action="store_true", help="Skip the slow checks that rarely change")
    parser.add_argument("--timing", action="store_true", help="Also write Cargo's build timing reports")
    args = parser.parse_args()
    root = ROOT
    logs = root / "target" / "check"
    logs.mkdir(parents=True, exist_ok=True)
    groups = plan(args, root, sys.executable)
    say(accelerators())
    results = []
    start = time.monotonic()
    with ThreadPoolExecutor(max_workers=len(groups)) as pool:
        for future in [pool.submit(run_group, name, steps, root, logs, results) for name, steps in groups.items()]:
            future.result()
    wall = time.monotonic() - start

    width = max((len(label) for _, label, _, _, _ in results), default=0)
    width = min(width, 100)
    say(f"\n{'result':<7} {'group':<8} {'time':>8}  step")
    for name, label, passed, took, _ in sorted(results, key=lambda r: -r[3]):
        shown = label if len(label) <= width else label[: width - 3] + "..."
        say(f"{'ok' if passed else 'FAILED':<7} {name:<8} {took:>7.1f}s  {shown}")
    total = sum(r[3] for r in results)
    say(f"\n{len(results)} steps, {total:.1f} s of work in {wall:.1f} s")
    failures = [r for r in results if not r[2]]
    for name, label, _, _, log in failures:
        say(f"FAILED: {label} ({log})")
    if args.timing:
        say(f"Cargo's timing reports: {root / 'target' / 'cargo-timings'}")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
