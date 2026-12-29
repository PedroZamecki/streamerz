"""Test release selection in disposable Git repositories with no GitHub connection."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent


class ReleaseVersion(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix="streamerz-version-")
        self.addCleanup(scratch.cleanup)
        self.repo = Path(scratch.name)
        self.output = self.repo / "output"
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Release Test")
        self.git("config", "user.email", "release@example.invalid")
        self.git("config", "commit.gpgsign", "false")
        self.git("config", "tag.gpgSign", "false")

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.repo, check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self, subject):
        self.git("commit", "-q", "--allow-empty", "-m", subject)

    def run_script(self, script, *args, **environment):
        self.output.unlink(missing_ok=True)
        result = subprocess.run(
            ["bash", str(ROOT / "dev" / script), *args], cwd=self.repo,
            env=dict(os.environ, GITHUB_OUTPUT=str(self.output), **environment),
            capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.stdout = result.stdout
        return dict(line.split("=", 1) for line in self.output.read_text().splitlines()) if self.output.exists() else {}

    def version(self, event="push"):
        return self.run_script("release-version.sh", event)

    def test_first_release_uses_full_history(self):
        self.commit("fix: first change")
        self.assertEqual(self.version(), {"tag": "v0.0.1", "last": ""})

    def test_patch_minor_and_major_in_order(self):
        self.commit("docs: baseline")
        self.git("tag", "v2.3.4")
        self.commit("perf(packaging): reuse staged files")
        self.assertEqual(self.version()["tag"], "v2.3.5")
        self.commit("feat: install an extra package")
        self.assertEqual(self.version()["tag"], "v2.4.0")
        self.commit("refactor(packaging)!: change the layout")
        self.assertEqual(self.version()["tag"], "v3.0.0")

    def test_a_version_chosen_by_hand_wins_until_it_is_released(self):
        self.commit("docs: baseline")
        self.git("tag", "v1.17.0")
        (self.repo / "packaging").mkdir()
        (self.repo / "packaging" / "next-version").write_text("1.17.1\n")
        self.commit("feat: something new")
        self.assertEqual(self.version()["tag"], "v1.17.1")
        self.git("tag", "v1.17.1")
        self.commit("feat: something newer")
        self.assertEqual(self.version()["tag"], "v1.18.0")

    def test_merge_subject_and_side_branch_tags_do_not_change_version(self):
        self.commit("docs: baseline")
        self.git("tag", "v1.2.3")
        self.git("switch", "-q", "-c", "topic")
        self.commit("fix: repair package")
        self.git("tag", "v99.0.0")
        self.git("switch", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "feat!: custom merge title", "topic")
        self.git("tag", "v1.3.0-rc.1")
        self.assertEqual(self.version(), {"tag": "v1.2.4", "last": "v1.2.3"})

    def test_same_tree_and_version_on_pr_and_main(self):
        self.commit("docs: baseline")
        self.git("tag", "v1.2.3")
        self.commit("feat: base release is still pending")
        self.git("switch", "-q", "-c", "topic")
        (self.repo / "package.txt").write_text("release fixture")
        self.git("add", "package.txt")
        self.git("commit", "-qm", "fix: repair package")
        self.git("switch", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "synthetic merge", "topic")
        pr_version = self.version("pull_request")
        pr_tree = self.git("rev-parse", "HEAD^{tree}")
        self.git("reset", "--hard", "HEAD^1")
        self.git("merge", "-q", "--no-ff", "-m", "Merge pull request #1", "topic")
        self.assertEqual(self.git("rev-parse", "HEAD^{tree}"), pr_tree)
        self.assertEqual(self.version(), pr_version)
        self.assertEqual(pr_version["tag"], "v1.3.0")

    def test_docs_only_pr_gets_preview_version_but_no_release(self):
        self.commit("docs: update help")
        sentinel = self.repo / "executed"
        self.assertEqual(self.run_script("release-version.sh", "pull_request",
                                         PR_TITLE=f"feat!: $(touch {sentinel})")["tag"], "v0.0.1")
        self.assertFalse(sentinel.exists())
        self.assertEqual(self.version(), {})

    def test_reuse_requires_same_repo_head_tree_version_and_live_pair(self):
        self.commit("docs: baseline")
        self.git("switch", "-q", "-c", "topic")
        self.commit("fix: repair package")
        head = self.git("rev-parse", "HEAD")
        self.git("switch", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "Merge pull request #1", "topic")
        key = f"v2.1.1-{self.git('rev-parse', 'HEAD^{tree}')}"
        windows, linux = (f"streamerz-{platform}-{key}" for platform in ("windows", "linux"))
        runs = self.repo / "runs.json"
        runs.write_text(json.dumps({
            "workflow_runs": [
                {"id": id, "head_repository": {"full_name": name}}
                for id, name in [(1, "fork/streamerz"), *((id, "owner/streamerz") for id in range(2, 6))]
            ],
        }))
        for id, entries in {
            2: [(windows, False), (linux, True)],
            3: [(windows, False), (linux.replace("v2.1.1", "v2.1.2"), False)],
            4: [(windows, False), (linux + "0", False)],
            5: [(windows, False), (linux, False)],
        }.items():
            (self.repo / f"artifacts-{id}.json").write_text(json.dumps({
                "artifacts": [{"name": name, "expired": expired} for name, expired in entries],
            }))
        # The API stand-in checks the request for the merged parent and evaluates the actual filter.
        gh = self.repo / "gh"
        gh.write_text(r"""#!/usr/bin/env bash
set -eu
[[ $1 == api && $2 == --paginate && $4 == --jq ]]
case $3 in
  *"/workflows/build.yml/runs?event=pull_request&status=success&head_sha=$TEST_HEAD&per_page=100")
    exec jq -r "$5" runs.json ;;
  */runs/*/artifacts\?per_page=100)
    id=${3%/artifacts*}
    exec jq -r "$5" "artifacts-${id##*/}.json" ;;
  *) exit 3 ;;
esac
""")
        gh.chmod(0o755)
        reuse = dict(TEST_HEAD=head, GH_REPO="owner/streamerz",
                     PATH=f"{self.repo}{os.pathsep}{os.environ['PATH']}")
        self.assertEqual(self.run_script("release-reuse.sh", key, **reuse), {"run": "5"})
        self.assertNotIn("::warning::", self.stdout)
        # Once the artifacts expire the release still happens, built again, and the run says so.
        (self.repo / "artifacts-5.json").write_text(json.dumps({
            "artifacts": [{"name": name, "expired": True} for name in (windows, linux)],
        }))
        self.assertEqual(self.run_script("release-reuse.sh", key, **reuse), {})
        self.assertIn("::warning::Building this release again", self.stdout)
        self.assertIn(key, self.stdout)

    def test_reuse_warns_when_the_commit_is_not_a_merge(self):
        self.commit("fix: pushed directly")
        self.assertEqual(self.run_script("release-reuse.sh", "v0.0.1-tree", GH_REPO="owner/streamerz"), {})
        self.assertIn("::warning::Building this release again", self.stdout)

    def publish(self, tag, tip):
        """The release job's guard followed by a stand-in for the deploy; says whether the deploy ran."""
        (self.repo / "ref.json").write_text(json.dumps({"object": {"sha": tip}}))
        gh = self.repo / "gh"
        gh.write_text(r"""#!/usr/bin/env bash
set -eu
[[ $1 == api && $2 == repos/owner/streamerz/git/ref/heads/main && $3 == --jq ]]
[[ -s ref.json ]] || exit 1
exec jq -r "$4" ref.json
""")
        gh.chmod(0o755)
        deployed = self.repo / "deployed"
        deployed.unlink(missing_ok=True)
        if not tip:
            (self.repo / "ref.json").write_text("")
        result = subprocess.run(
            ["bash", "-ec", 'bash "$1" publish "$2"; touch deployed', "release",
             str(ROOT / "dev" / "release-version.sh"), tag],
            cwd=self.repo, capture_output=True, text=True,
            env=dict(os.environ, GITHUB_OUTPUT=str(self.output), GH_REPO="owner/streamerz",
                     PATH=f"{self.repo}{os.pathsep}{os.environ['PATH']}"),
        )
        self.assertEqual(result.returncode == 0, deployed.exists(), result.stdout + result.stderr)
        return deployed.exists()

    def test_rerun_of_an_older_release_never_deploys(self):
        self.commit("docs: baseline")
        self.git("tag", "v1.0.0")
        self.commit("fix: merge A, whose release failed")
        older = self.git("rev-parse", "HEAD")
        self.commit("fix: merge B")
        newer = self.git("rev-parse", "HEAD")
        self.git("tag", "v1.0.1")
        self.git("checkout", "-q", older)
        # The rerun can't see B's tag from its history, so it picks the same version.
        self.assertEqual(self.version()["tag"], "v1.0.1")
        self.assertFalse(self.publish("v1.0.1", newer))
        # Nor when B deployed its repositories and failed before tagging, or B has a higher version.
        self.git("tag", "-d", "v1.0.1")
        self.assertFalse(self.publish("v1.0.1", newer))
        self.git("tag", "v1.1.0", newer)
        self.assertFalse(self.publish("v1.0.1", newer))

    def test_newest_commit_of_main_publishes_unless_its_tag_is_taken(self):
        self.commit("docs: baseline")
        older = self.git("rev-parse", "HEAD")
        self.commit("fix: newest merge")
        head = self.git("rev-parse", "HEAD")
        self.assertTrue(self.publish("v1.0.1", head))
        # A rerun after the tag was made for this same commit isn't someone else's release.
        self.git("tag", "v1.0.1")
        self.assertTrue(self.publish("v1.0.1", head))
        self.git("tag", "-f", "v1.0.1", older)
        self.assertFalse(self.publish("v1.0.1", head))
        # No answer about main means no publishing.
        self.assertFalse(self.publish("v1.0.2", ""))

    def test_workflow_checks_right_before_the_first_publishing_step(self):
        workflow = (ROOT / ".github" / "workflows" / "build.yml").read_text()
        release = workflow[workflow.index("\n  release:\n"):]
        steps = release.split("\n      - ")
        guard, = (i for i, step in enumerate(steps) if 'release-version.sh publish "$TAG"' in step)
        deploy, = (i for i, step in enumerate(steps) if "actions/deploy-pages@" in step)
        create, = (i for i, step in enumerate(steps) if "gh release create" in step)
        self.assertEqual(deploy, guard + 1)
        self.assertLess(deploy, create)
        self.assertNotIn("continue-on-error", release)
        self.assertNotIn("if:", steps[guard] + steps[deploy])

    def test_ci_workflows_use_separate_rust_caches_without_sccache_and_paginate_cleanup(self):
        lint = (ROOT / ".github" / "workflows" / "lint.yml").read_text()
        build = (ROOT / ".github" / "workflows" / "build.yml").read_text()
        cleanup = (ROOT / ".github" / "workflows" / "cleanup.yml").read_text()
        for name, text in (("lint.yml", lint), ("build.yml", build)):
            self.assertNotIn("sccache", text, f"{name} must not use sccache on GHA cache")
            self.assertNotIn("SCCACHE_GHA_ENABLED", text)
        self.assertIn('shared-key: "linux-lint"', lint)
        # The cache action reads the target folder from inside the workspace's own.
        self.assertIn("voice -> target", lint)
        self.assertNotIn("voice -> voice/target", lint)
        self.assertIn('shared-key: "linux-release"', build)
        self.assertIn('shared-key: "windows-release"', build)
        self.assertIn("Cache Streamerz-Voice (Linux)", build)
        self.assertIn("Cache Streamerz-Voice (Windows)", build)
        self.assertIn("actions/caches?per_page=100", cleanup)
        self.assertIn("--paginate", cleanup)

    def test_only_main_saves_rust_caches_and_main_keeps_them_warm(self):
        # A pull request reads only main's caches, so a pull request saving its own just costs minutes.
        import re
        workflows = ROOT / ".github" / "workflows"
        build = (workflows / "build.yml").read_text()
        lint = (workflows / "lint.yml").read_text()
        for name, text in (("build.yml", build), ("lint.yml", lint)):
            for job, block in re.findall(r"\n  ([\w-]+):\n(.*?)(?=\n  [\w-]+:\n|\Z)", text, re.S):
                for use in re.findall(r"uses: Swatinem/rust-cache@v2\n(?:\s+with:\n(?:\s{10,}.*\n?)+)", block):
                    if not job.startswith("warm-"):
                        self.assertIn("save-if: ${{ github.ref == 'refs/heads/main' }}", use, f"{name} {job}")
        self.assertIn("  push:\n    branches: [main]", lint)
        for job in ("warm-linux:", "warm-windows:"):
            self.assertIn(job, build)
        self.assertEqual(build.count("needs.version.outputs.reuse != '' || needs.version.outputs.tag == ''"), 2)
        self.assertIn("cache: windows-test", build)

    def test_windows_unit_tests_run_beside_the_release_build_and_gate_the_release(self):
        build = (ROOT / ".github" / "workflows" / "build.yml").read_text()
        windows = build.split("\n  windows:\n", 1)[1].split("\n  linux:\n", 1)[0]
        tests = build.split("\n  windows-test:\n", 1)[1].split("\n  warm-linux:\n", 1)[0]
        self.assertNotIn("cargo test", windows)
        self.assertIn("cargo test --profile ci-test --locked --bin Streamerz", tests)
        self.assertNotIn("--release", tests)
        release = build.split("\n  release:\n", 1)[1]
        self.assertIn("needs: [version, windows, windows-test, linux]", release)
        self.assertIn("needs.windows-test.result == 'success' || needs.windows-test.result == 'skipped'", release)

    def test_cleanup_keeps_main_caches_and_drops_only_replaced_or_stale_ones(self):
        import re
        import sys
        cleanup = (ROOT / ".github" / "workflows" / "cleanup.yml").read_text()
        script = re.search(r"<<'PY'\n(.*?)\n\s*PY\n", cleanup, re.S).group(1)
        script = "\n".join(line[10:] for line in script.splitlines())
        caches = [
            {"id": 1, "key": "v0-rust-linux-release-Linux-x64-env-lockA", "ref": "refs/heads/main", "created_at": "2020-01-01T00:00:00Z", "last_accessed_at": "2020-01-01T00:00:00Z"},
            {"id": 2, "key": "v0-rust-linux-release-Linux-x64-env-lockB", "ref": "refs/heads/main", "created_at": "2020-01-02T00:00:00Z", "last_accessed_at": "2020-01-02T00:00:00Z"},
            {"id": 3, "key": "tiktok-extension-state-h-1-1", "ref": "refs/heads/main", "created_at": "2020-01-01T00:00:00Z", "last_accessed_at": "2020-01-01T00:00:00Z"},
            {"id": 4, "key": "tiktok-extension-state-h-2-1", "ref": "refs/heads/main", "created_at": "2020-01-02T00:00:00Z", "last_accessed_at": "2020-01-02T00:00:00Z"},
            {"id": 5, "key": "apt-deps-lint-v1-Linux", "ref": "refs/pull/9/merge", "created_at": "2020-01-01T00:00:00Z", "last_accessed_at": "2020-01-01T00:00:00Z"},
            {"id": 6, "key": "sccache/abc", "ref": "refs/heads/main", "created_at": "2099-01-01T00:00:00Z", "last_accessed_at": "2099-01-01T00:00:00Z"},
            {"id": 7, "key": "apt-deps-lint-v1-Linux", "ref": "refs/pull/10/merge", "created_at": "2099-01-01T00:00:00Z", "last_accessed_at": "2099-01-01T00:00:00Z"},
        ]
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as listing:
            listing.write("\n".join(json.dumps(c) for c in caches))
            listing.flush()
            out = subprocess.run([sys.executable, "-c", script, listing.name], capture_output=True, text=True, check=True).stdout
        self.assertEqual(sorted(int(line.split("\t")[0]) for line in out.splitlines()), [1, 5, 6])

    def test_each_workflow_has_one_always_running_gate_for_the_ruleset(self):
        # main's ruleset requires lint-ok and build-ok: they must run on every pull request (no path
        # filter) and fail when any job they wait for failed or was cancelled.
        workflows = ROOT / ".github" / "workflows"
        lint = (workflows / "lint.yml").read_text()
        build = (workflows / "build.yml").read_text()
        for text in (lint, build):
            pull_request = text.split("\n  pull_request:", 1)[1].split("\n  push:", 1)[0]
            self.assertNotIn("paths", pull_request)
        for text, gate, needs in ((lint, "lint-ok", "[rust, clippy, scripts, commits]"),
                                  (build, "build-ok", "[version, windows, windows-test, linux]")):
            job = text.split(f"\n  {gate}:\n", 1)[1].split("\n  release:\n", 1)[0]
            self.assertIn("if: always()", job)
            self.assertIn(f"needs: {needs}", job)
            self.assertIn("success|skipped) ;; *) exit 1", job)
        self.assertIn("python3 dev/locale.py check", lint)
