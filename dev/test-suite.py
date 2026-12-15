#!/usr/bin/env python3
"""Categorized fast/full test suite orchestrator and profiler for Streamerz.

Runs selected test suites in parallel, parses individual pass/fail/skip counts
and per-suite durations, flags slow regressions (>5s by default), prints an
ASCII summary table, and optionally writes a JSON report.

Examples:
    python3 -P dev/test-suite.py --suite python,contracts,js
    python3 -P dev/test-suite.py --suite all --json-report target/test-report.json
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
import json
from pathlib import Path
import re
import subprocess
import sys
import time
from typing import Any

ROOT = Path(__file__).resolve().parent.parent

SUITE_ORDER = ("unit", "frontend", "js", "python", "contracts", "obs")
VALID_SUITES = set(SUITE_ORDER) | {"all"}

CARGO_RESULT_RE = re.compile(
    r"test result:\s+\w+\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)
UNITTEST_RAN_RE = re.compile(r"Ran\s+(\d+)\s+tests?\s+in\s+([\d.]+)s")
UNITTEST_FAIL_RE = re.compile(r"failures=(\d+)")
UNITTEST_ERR_RE = re.compile(r"errors=(\d+)")
UNITTEST_SKIP_RE = re.compile(r"skipped=(\d+)")

TAP_COUNT_RE = re.compile(r"^#\s+(pass|fail|skipped|cancelled|todo)\s+(\d+)\s*$", re.MULTILINE)
TAP_CASE_RE = re.compile(
    r"^(?:ok|not ok)\s+\d+\s+-\s+(.+?)\r?\n\s+---\r?\n(.*?)\r?\n\s+\.\.\.",
    re.MULTILINE | re.DOTALL,
)
TAP_DUR_RE = re.compile(r"duration_ms:\s*([\d.]+)")
CONTRACT_SUMMARY_RE = re.compile(r"SUMMARY\s+passed=(\d+)\s+failed=(\d+)\s+skipped=(\d+)")


@dataclass
class SlowItem:
    suite: str
    name: str
    duration_s: float


@dataclass
class SuiteResult:
    suite: str
    passed: int = 0
    failed: int = 0
    skipped: int = 0
    duration_s: float = 0.0
    exit_code: int = 0
    slow: bool = False
    slow_tests: list[SlowItem] = field(default_factory=list)
    commands: list[str] = field(default_factory=list)
    output_tail: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return self.exit_code == 0 and self.failed == 0


def parse_suite_selection(raw_values: list[str]) -> list[str]:
    """Expand comma-separated suite flags and 'all' while preserving canonical order."""
    picked: list[str] = []
    for raw in raw_values:
        for token in raw.split(","):
            name = token.strip().lower()
            if not name:
                continue
            if name not in VALID_SUITES:
                raise ValueError(
                    f"Unknown suite {name!r}. Valid choices: {', '.join((*SUITE_ORDER, 'all'))}"
                )
            if name == "all":
                for s in SUITE_ORDER:
                    if s not in picked:
                        picked.append(s)
            elif name not in picked:
                picked.append(name)
    return picked or list(SUITE_ORDER)


def parse_cargo_output(text: str) -> tuple[int, int, int]:
    passed = failed = skipped = 0
    for m in CARGO_RESULT_RE.finditer(text):
        passed += int(m.group(1))
        failed += int(m.group(2))
        skipped += int(m.group(3))
    return passed, failed, skipped


def parse_unittest_output(text: str) -> tuple[int, int, int]:
    m = UNITTEST_RAN_RE.search(text)
    if not m:
        return 0, 0, 0
    total = int(m.group(1))
    failures = int(UNITTEST_FAIL_RE.search(text).group(1)) if UNITTEST_FAIL_RE.search(text) else 0
    errors = int(UNITTEST_ERR_RE.search(text).group(1)) if UNITTEST_ERR_RE.search(text) else 0
    skipped = int(UNITTEST_SKIP_RE.search(text).group(1)) if UNITTEST_SKIP_RE.search(text) else 0
    failed = failures + errors
    passed = max(0, total - failed - skipped)
    return passed, failed, skipped


def parse_tap_output(text: str, suite: str, slow_threshold: float) -> tuple[int, int, int, list[SlowItem]]:
    counts = {"pass": 0, "fail": 0, "skipped": 0, "cancelled": 0, "todo": 0}
    for m in TAP_COUNT_RE.finditer(text):
        counts[m.group(1)] += int(m.group(2))
    slow_items: list[SlowItem] = []
    for m in TAP_CASE_RE.finditer(text):
        test_name = m.group(1).strip()
        dur_m = TAP_DUR_RE.search(m.group(2))
        if dur_m:
            dur_s = float(dur_m.group(1)) / 1000.0
            if dur_s > slow_threshold:
                slow_items.append(SlowItem(suite=suite, name=test_name, duration_s=round(dur_s, 3)))
    passed = counts["pass"]
    failed = counts["fail"] + counts["cancelled"]
    skipped = counts["skipped"] + counts["todo"]
    return passed, failed, skipped, slow_items


def parse_contracts_output(text: str) -> tuple[int, int, int]:
    m = CONTRACT_SUMMARY_RE.search(text)
    if m:
        return int(m.group(1)), int(m.group(2)), int(m.group(3))
    return 0, 0, 0


def suite_commands(suite: str, python: str) -> list[tuple[str, list[str]]]:
    """Return list of (parser_kind, argv) commands for a given suite."""
    if suite == "unit":
        return [(
            "cargo",
            ["cargo", "test", "--profile", "ci-test", "--workspace", "--exclude", "streamerz-frontend", "--locked"],
        )]
    if suite == "frontend":
        return [(
            "cargo",
            ["cargo", "test", "--profile", "ci-test", "-p", "streamerz-frontend", "--features", "test-support", "--locked"],
        )]
    if suite == "js":
        return [
            (
                "tap",
                [
                    "node",
                    "--test",
                    "--test-reporter=tap",
                    "dev/tiktok-extension.test.mjs",
                    "dev/moderation-extension.test.mjs",
                    "dev/stream-check.test.mjs",
                    "dev/overlays-client.test.mjs",
                    "dev/overlays-examples.test.mjs",
                ],
            ),
            ("script", ["node", "dev/test-subathon-overlay.cjs"]),
        ]
    if suite == "python":
        return [
            ("unittest", [python, "-P", "-m", "unittest", "discover", "-s", "dev", "-p", "test_*.py", "-v"]),
        ]
    if suite == "contracts":
        return [
            ("contracts", [python, "-P", "dev/verify-contracts.py"]),
        ]
    if suite == "obs":
        return [
            ("unittest", [python, "-P", "-m", "unittest", "discover", "-s", "dev", "-p", "test_fake_obs.py", "-v"]),
        ]
    raise ValueError(f"Unsupported suite: {suite}")


def run_suite(suite: str, root: Path, python: str, slow_threshold: float) -> SuiteResult:
    result = SuiteResult(suite=suite)
    start = time.monotonic()
    combined_lines: list[str] = []

    for parser_kind, cmd in suite_commands(suite, python):
        result.commands.append(" ".join(cmd))
        step_start = time.monotonic()
        try:
            proc = subprocess.run(
                cmd,
                cwd=root,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            rc = proc.returncode
            out = proc.stdout or ""
        except OSError as exc:
            rc = 127
            out = f"Failed to execute {cmd[0]}: {exc}\n"
        step_dur = time.monotonic() - step_start

        if rc != 0 and result.exit_code == 0:
            result.exit_code = rc
        combined_lines.extend(out.splitlines())

        if parser_kind == "cargo":
            p, f, s = parse_cargo_output(out)
            result.passed += p
            result.failed += f
            result.skipped += s
        elif parser_kind == "unittest":
            p, f, s = parse_unittest_output(out)
            result.passed += p
            result.failed += f
            result.skipped += s
        elif parser_kind == "tap":
            p, f, s, slow = parse_tap_output(out, suite, slow_threshold)
            result.passed += p
            result.failed += f
            result.skipped += s
            result.slow_tests.extend(slow)
        elif parser_kind == "contracts":
            p, f, s = parse_contracts_output(out)
            result.passed += p
            result.failed += f
            result.skipped += s
        elif parser_kind == "script":
            if rc == 0:
                result.passed += 1
            else:
                result.failed += 1
            if step_dur > slow_threshold:
                result.slow_tests.append(SlowItem(suite=suite, name=cmd[-1], duration_s=round(step_dur, 3)))

        if rc != 0 and result.failed == 0:
            result.failed += 1

    result.duration_s = round(time.monotonic() - start, 3)
    result.slow = result.duration_s > slow_threshold or bool(result.slow_tests)
    result.output_tail = combined_lines[-40:]
    return result


def format_ascii_table(results: list[SuiteResult], wall_s: float, slow_threshold: float) -> str:
    """Render a clean pure-ASCII summary table (no em/en dashes or Unicode glyphs)."""
    headers = ("Suite", "Status", "Passed", "Failed", "Skipped", "Duration", "Flags")
    rows: list[tuple[str, ...]] = []
    for r in results:
        status = "PASS" if r.ok else "FAIL"
        flags = "SLOW" if r.slow else "OK"
        rows.append((
            r.suite,
            status,
            str(r.passed),
            str(r.failed),
            str(r.skipped),
            f"{r.duration_s:.2f}s",
            flags,
        ))

    total_passed = sum(r.passed for r in results)
    total_failed = sum(r.failed for r in results)
    total_skipped = sum(r.skipped for r in results)
    total_work = sum(r.duration_s for r in results)
    overall_status = "PASS" if all(r.ok for r in results) else "FAIL"
    overall_flags = "SLOW" if any(r.slow for r in results) else "OK"
    totals_row = (
        "TOTAL",
        overall_status,
        str(total_passed),
        str(total_failed),
        str(total_skipped),
        f"{wall_s:.2f}s",
        overall_flags,
    )

    all_rows = [headers, *rows, totals_row]
    widths = [max(len(row[i]) for row in all_rows) for i in range(len(headers))]
    right_align = {2, 3, 4, 5}

    def border(char: str = "-") -> str:
        return "+" + "+".join(char * (w + 2) for w in widths) + "+"

    def render_row(row: tuple[str, ...]) -> str:
        cells = []
        for idx, val in enumerate(row):
            if idx in right_align:
                cells.append(" " + val.rjust(widths[idx]) + " ")
            else:
                cells.append(" " + val.ljust(widths[idx]) + " ")
        return "|" + "|".join(cells) + "|"

    lines = [
        border("-"),
        render_row(headers),
        border("="),
        *(render_row(r) for r in rows),
        border("-"),
        render_row(totals_row),
        border("-"),
        f"Wall time: {wall_s:.2f}s (sum of suites: {total_work:.2f}s, slow threshold: {slow_threshold:.1f}s)",
    ]

    slow_lines: list[str] = []
    for r in results:
        if r.duration_s > slow_threshold:
            slow_lines.append(f"  [SLOW SUITE] {r.suite}: {r.duration_s:.2f}s (> {slow_threshold:.1f}s)")
        for item in r.slow_tests:
            slow_lines.append(f"  [SLOW TEST]  {item.suite} :: {item.name}: {item.duration_s:.2f}s")
    if slow_lines:
        lines.append("Slow regressions flagged:")
        lines.extend(slow_lines)

    return "\n".join(lines)


def build_json_report(results: list[SuiteResult], wall_s: float, slow_threshold: float) -> dict[str, Any]:
    return {
        "ok": all(r.ok for r in results),
        "wallSeconds": round(wall_s, 3),
        "slowThresholdSeconds": slow_threshold,
        "totals": {
            "passed": sum(r.passed for r in results),
            "failed": sum(r.failed for r in results),
            "skipped": sum(r.skipped for r in results),
        },
        "suites": [
            {
                "suite": r.suite,
                "ok": r.ok,
                "exitCode": r.exit_code,
                "passed": r.passed,
                "failed": r.failed,
                "skipped": r.skipped,
                "durationSeconds": r.duration_s,
                "slow": r.slow,
                "commands": r.commands,
                "slowTests": [
                    {"name": item.name, "durationSeconds": item.duration_s}
                    for item in r.slow_tests
                ],
            }
            for r in results
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run and profile categorized Streamerz test suites.")
    parser.add_argument(
        "--suite",
        action="append",
        default=[],
        help="Comma-separated suites to run: unit, frontend, js, python, contracts, obs, all (default: all)",
    )
    parser.add_argument("--json-report", type=Path, default=None, help="Optional path to write JSON summary report")
    parser.add_argument(
        "--slow-threshold",
        type=float,
        default=5.0,
        help="Flag suites or individual tests slower than this many seconds (default: 5.0)",
    )
    parser.add_argument("--max-workers", type=int, default=None, help="Maximum concurrent suite workers")
    args = parser.parse_args(argv)

    try:
        selected = parse_suite_selection(args.suite)
    except ValueError as exc:
        parser.error(str(exc))

    workers = args.max_workers or max(1, len(selected))
    start = time.monotonic()
    by_name: dict[str, SuiteResult] = {}

    with ThreadPoolExecutor(max_workers=workers) as pool:
        future_map = {
            pool.submit(run_suite, suite, ROOT, sys.executable, args.slow_threshold): suite
            for suite in selected
        }
        for future in as_completed(future_map):
            res = future.result()
            by_name[res.suite] = res

    wall_s = time.monotonic() - start
    ordered_results = [by_name[s] for s in selected]

    for res in ordered_results:
        if not res.ok:
            print(f"\n--- FAILED SUITE: {res.suite} (exit {res.exit_code}) ---")
            for line in res.output_tail:
                print(line)

    print()
    print(format_ascii_table(ordered_results, wall_s, args.slow_threshold))

    if args.json_report is not None:
        report = build_json_report(ordered_results, wall_s, args.slow_threshold)
        args.json_report.parent.mkdir(parents=True, exist_ok=True)
        args.json_report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(f"JSON report written to {args.json_report}")

    return 0 if all(r.ok for r in ordered_results) else 1


if __name__ == "__main__":
    sys.exit(main())
