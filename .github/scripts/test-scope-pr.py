#!/usr/bin/env python3
"""Unit and integration tests for .github/scripts/scope-pr.py."""

from __future__ import annotations

import ast
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
SCOPE_SCRIPT = SCRIPT_DIR / "scope-pr.py"


def load_scope_module():
    spec = importlib.util.spec_from_file_location("scope_pr", SCOPE_SCRIPT)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["scope_pr"] = module
    spec.loader.exec_module(module)
    return module


scope = load_scope_module()

EXPECTED_E2E_ENTRIES = [
    {
        "desktop": "hyprland",
        "packages": "hyprland kwin mesa",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "sway",
        "packages": "sway",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "niri",
        "packages": "sway niri mesa",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "kwin",
        "packages": "kwin mesa",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "mutter",
        "packages": "mutter mesa dbus",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "x11",
        "packages": "xorg-server-xvfb libxcb xorg-xrandr",
        "tests": "dsplr-backend dsplr",
    },
    {
        "desktop": "xorg",
        "harness": "x11",
        "test": "xorg_e2e",
        "packages": "xorg-server xf86-video-dummy libxcb xorg-xrandr dbus",
        "tests": "dsplr-backend dsplr",
        "env": "DSPLR_E2E_X11_SERVER=xorg DSPLR_E2E_XORG_MAY_TAKE_SESSION=1",
    },
    {
        "desktop": "gui",
        "harness": "sway",
        "test": "gui_e2e",
        "packages": "sway vulkan-swrast wtype grim",
        "tests": "dsplr",
        "lib": "dsplr-gui",
        "env": "VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json",
    },
]


# What scope-pr.py selects, spelled out rather than read from its lists, so a
# job or a check dropped there fails these tests.
JOBS = ["linux", "package", "e2e"]
LINUX_CHECKS = ["deny", "audit"]
EVERYTHING = {"linux", "package", "e2e", "deny", "audit"}
CRATE_SOURCE = {"linux", "package"}


def enabled_jobs(result) -> set[str]:
    return {name for name, run in result.jobs.items() if run}


def summary_label(name: str) -> str:
    return f"cargo-{name}, in `linux`" if name in LINUX_CHECKS else f"`{name}`"


class ScopeRulesTest(unittest.TestCase):
    def assertFullRun(self, result) -> None:
        self.assertEqual(enabled_jobs(result), EVERYTHING)
        self.assertEqual(list(result.e2e_desktops), list(scope.ALL_E2E_DESKTOPS))
        self.assertEqual(result.e2e_matrix(), EXPECTED_E2E_ENTRIES)

    def test_non_pr_events_always_run_everything(self) -> None:
        for event in ("push", "workflow_dispatch", "schedule"):
            with self.subTest(event=event):
                result = scope.compute_scope(event, ["README.md"])
                self.assertTrue(result.full_run)
                self.assertFullRun(result)

    def test_docs_and_repo_meta_only_skips_all_jobs(self) -> None:
        docs_files = [
            "docs/backlog/README.md",
            "docs/plan/refactor.md",
            "AGENTS.md",
            "CHANGELOG.md",
            ".editorconfig",
            ".git-blame-ignore-revs",
            ".gitattributes",
            ".gitignore",
            ".github/CODEOWNERS",
            ".github/PULL_REQUEST_TEMPLATE.md",
            ".github/ISSUE_TEMPLATE/bug_report.md",
            ".github/dependabot.yml",
            ".github/workflows/cron.yml",
            ".github/workflows/pr-closed.yml",
        ]
        result = scope.compute_scope("pull_request", docs_files)
        self.assertFalse(result.full_run)
        self.assertEqual(enabled_jobs(result), set())
        self.assertEqual(result.e2e_desktops, ())
        self.assertEqual(result.e2e_matrix(), [])

        summary = scope.render_scope_summary(result)
        for name in EVERYTHING:
            self.assertIn(f"| {summary_label(name)} | Skip |", summary)
        self.assertIn("only docs/repo-meta files changed", summary)

    def test_package_meta_files_trigger_only_package(self) -> None:
        for path in ("README.md", "LICENSE"):
            with self.subTest(path=path):
                decision = scope.classify_file(path)
                self.assertNotIn("unrecognized", decision.reason)
                self.assertEqual(decision.jobs, frozenset({"package"}))
                self.assertEqual(decision.e2e, frozenset())

                result = scope.compute_scope("pull_request", [path])
                self.assertFalse(result.full_run)
                self.assertEqual(enabled_jobs(result), {"package"})
                self.assertEqual(result.e2e_desktops, ())
                self.assertEqual(result.e2e_matrix(), [])

                summary = scope.render_scope_summary(result)
                self.assertIn("| `package` | Run |", summary)
                self.assertIn("| `linux` | Skip |", summary)

    def test_aur_packaging_files_skip_all_jobs(self) -> None:
        aur_files = [
            "pkg/aur/.gitignore",
            "pkg/aur/LICENSE",
            "pkg/aur/PKGBUILD-bin.in",
        ]
        for path in aur_files:
            with self.subTest(path=path):
                decision = scope.classify_file(path)
                self.assertNotIn("unrecognized", decision.reason)
                self.assertEqual(decision.jobs, frozenset())
                self.assertEqual(decision.e2e, frozenset())

        result = scope.compute_scope("pull_request", aur_files)
        self.assertFalse(result.full_run)
        self.assertEqual(enabled_jobs(result), set())
        self.assertEqual(result.e2e_desktops, ())
        self.assertEqual(result.e2e_matrix(), [])

        summary = scope.render_scope_summary(result)
        for name in EVERYTHING:
            self.assertIn(f"| {summary_label(name)} | Skip |", summary)
        self.assertIn("only AUR packaging metadata changed", summary)
        self.assertNotIn("only docs/repo-meta files changed", summary)

        mixed = scope.compute_scope(
            "pull_request", ["CHANGELOG.md", "pkg/aur/PKGBUILD-bin.in"]
        )
        self.assertFalse(mixed.full_run)
        self.assertEqual(enabled_jobs(mixed), set())
        mixed_summary = scope.render_scope_summary(mixed)
        self.assertIn("only docs/repo-meta/packaging files changed", mixed_summary)

    def test_tool_config_files(self) -> None:
        cases = [
            ("rustfmt.toml", {"linux"}),
            ("clippy.toml", {"linux"}),
            ("deny.toml", {"linux", "deny"}),
            (".config/nextest.toml", {"linux"}),
        ]
        for path, expected in cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(enabled_jobs(result), expected)
                self.assertEqual(result.e2e_desktops, ())

    def test_global_triggers_run_everything(self) -> None:
        globals_list = [
            ".github/workflows/ci.yml",
            ".github/scripts/scope-pr.py",
            ".github/scripts/test-scope-pr.py",
            ".cargo/config.toml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
        ]
        for path in globals_list:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertFullRun(result)

    def test_crate_manifests_trigger_deny_and_audit(self) -> None:
        gui_manifest = scope.compute_scope(
            "pull_request", ["crates/dsplr-gui/Cargo.toml"]
        )
        self.assertEqual(enabled_jobs(gui_manifest), EVERYTHING)
        self.assertEqual(gui_manifest.e2e_desktops, ("gui",))

        for path in (
            "crates/dsplr-model/Cargo.toml",
            "crates/dsplr-config/Cargo.toml",
            "crates/dsplr-core/Cargo.toml",
            "crates/dsplr-persist/Cargo.toml",
            "crates/dsplr-backend/Cargo.toml",
            "apps/dsplr/Cargo.toml",
        ):
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertFullRun(result)

    def test_shared_crates_run_all_e2e_without_deny_audit(self) -> None:
        for path in (
            "crates/dsplr-model/src/layout.rs",
            "crates/dsplr-config/src/keys.rs",
            "crates/dsplr-core/src/editor.rs",
            "crates/dsplr-core/src/snapshots/dialog.txt",
        ):
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(
                    enabled_jobs(result), CRATE_SOURCE | {"e2e"}
                )
                self.assertTrue(result.jobs["package"])
                self.assertFalse(result.jobs["deny"])
                self.assertFalse(result.jobs["audit"])
                self.assertEqual(
                    list(result.e2e_desktops), list(scope.ALL_E2E_DESKTOPS)
                )

    def test_gui_only_changes(self) -> None:
        for path in (
            "crates/dsplr-gui/src/window.rs",
            "apps/dsplr/src/gui.rs",
            "apps/dsplr/tests/gui_e2e.rs",
        ):
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(
                    enabled_jobs(result), CRATE_SOURCE | {"e2e"}
                )
                self.assertEqual(result.e2e_desktops, ("gui",))

    def test_persist_mapping(self) -> None:
        cases = [
            ("crates/dsplr-persist/src/hyprland/save.rs", ("hyprland",)),
            (
                "crates/dsplr-persist/src/hyprland/fixtures/nwg-displays-monitors.lua",
                ("hyprland",),
            ),
            ("crates/dsplr-persist/src/sway/write.rs", ("sway", "gui")),
            ("crates/dsplr-persist/src/niri/save.rs", ("niri",)),
            ("crates/dsplr-persist/src/login.rs", ("x11", "xorg")),
            ("crates/dsplr-persist/src/login/tests.rs", ("x11", "xorg")),
            ("crates/dsplr-persist/src/profile.rs", scope.ALL_E2E_DESKTOPS),
            ("crates/dsplr-persist/src/kanshi/mod.rs", scope.ALL_E2E_DESKTOPS),
            ("crates/dsplr-persist/src/lib.rs", scope.ALL_E2E_DESKTOPS),
        ]
        for path, desktops in cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(
                    enabled_jobs(result), CRATE_SOURCE | {"e2e"}
                )
                self.assertEqual(result.e2e_desktops, desktops)

    def test_backend_mapping(self) -> None:
        cases = [
            ("crates/dsplr-backend/src/hyprland/ipc.rs", ("hyprland",)),
            ("crates/dsplr-backend/tests/hyprland_e2e.rs", ("hyprland",)),
            (
                "crates/dsplr-backend/src/wlr/connection.rs",
                ("hyprland", "sway", "niri", "gui"),
            ),
            (
                "crates/dsplr-backend/protocols/wlr-output-management-unstable-v1.xml",
                ("hyprland", "sway", "niri", "gui"),
            ),
            ("crates/dsplr-backend/src/kde/plan.rs", ("kwin",)),
            ("crates/dsplr-backend/protocols/kde-output-device-v2.xml", ("kwin",)),
            ("crates/dsplr-backend/tests/kwin_e2e.rs", ("kwin",)),
            ("crates/dsplr-backend/src/gnome/bus.rs", ("mutter",)),
            ("crates/dsplr-backend/tests/mutter_e2e.rs", ("mutter",)),
            ("crates/dsplr-backend/src/randr/plan.rs", ("x11", "xorg")),
            ("crates/dsplr-backend/tests/x11_e2e.rs", ("x11",)),
            ("crates/dsplr-backend/tests/xorg_e2e.rs", ("xorg",)),
            (
                "crates/dsplr-backend/protocols/wayland.xml",
                ("hyprland", "sway", "niri", "kwin", "gui"),
            ),
            ("crates/dsplr-backend/tests/sway_e2e.rs", ("sway",)),
            ("crates/dsplr-backend/tests/niri_e2e.rs", ("niri",)),
            ("crates/dsplr-backend/src/lib.rs", scope.ALL_E2E_DESKTOPS),
            ("crates/dsplr-backend/src/detect.rs", scope.ALL_E2E_DESKTOPS),
            ("crates/dsplr-backend/src/wayland/client.rs", scope.ALL_E2E_DESKTOPS),
            ("crates/dsplr-backend/build.rs", scope.ALL_E2E_DESKTOPS),
        ]
        for path, desktops in cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(
                    enabled_jobs(result), CRATE_SOURCE | {"e2e"}
                )
                self.assertEqual(result.e2e_desktops, desktops)

    def test_backend_fixtures_skip_e2e(self) -> None:
        result = scope.compute_scope(
            "pull_request",
            ["crates/dsplr-backend/tests/fixtures/hyprland/monitors-all.json"],
        )
        self.assertEqual(enabled_jobs(result), CRATE_SOURCE)
        self.assertFalse(result.jobs["e2e"])
        self.assertEqual(result.e2e_desktops, ())
        self.assertEqual(result.e2e_matrix(), [])

    def test_app_mapping(self) -> None:
        cases = [
            ("apps/dsplr/tests/hyprland_e2e.rs", ("hyprland",)),
            ("apps/dsplr/tests/sway_e2e.rs", ("sway",)),
            ("apps/dsplr/tests/niri_e2e.rs", ("niri",)),
            ("apps/dsplr/tests/kwin_e2e.rs", ("kwin",)),
            ("apps/dsplr/tests/mutter_e2e.rs", ("mutter",)),
            ("apps/dsplr/tests/x11_e2e.rs", ("x11",)),
            ("apps/dsplr/tests/xorg_e2e.rs", ("xorg",)),
            ("apps/dsplr/tests/gui_e2e.rs", ("gui",)),
            ("apps/dsplr/src/gui.rs", ("gui",)),
            ("apps/dsplr/src/main.rs", scope.ALL_E2E_DESKTOPS),
            ("apps/dsplr/src/apply.rs", scope.ALL_E2E_DESKTOPS),
        ]
        for path, desktops in cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(
                    enabled_jobs(result), CRATE_SOURCE | {"e2e"}
                )
                self.assertEqual(result.e2e_desktops, desktops)

    def test_e2e_shell_scripts_vs_rust_support_files(self) -> None:
        shell_cases = [
            ("tests/e2e/headless-hyprland.sh", ("hyprland",)),
            ("tests/e2e/headless-sway.sh", ("sway", "gui")),
            ("tests/e2e/headless-niri.sh", ("niri",)),
            ("tests/e2e/headless-kwin.sh", ("kwin",)),
            ("tests/e2e/headless-mutter.sh", ("mutter",)),
            ("tests/e2e/headless-x11.sh", ("x11", "xorg")),
            ("tests/e2e/x-guard.sh", scope.ALL_E2E_DESKTOPS),
            ("tests/e2e/vm/guest.sh", scope.ALL_E2E_DESKTOPS),
        ]
        for path, desktops in shell_cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(enabled_jobs(result), {"e2e"})
                self.assertEqual(result.e2e_desktops, desktops)

        rust_cases = [
            ("tests/e2e/hyprland_support.rs", ("hyprland",)),
            ("tests/e2e/sway_support.rs", ("sway", "gui")),
            ("tests/e2e/niri_support.rs", ("niri",)),
            ("tests/e2e/kwin_support.rs", ("kwin",)),
            ("tests/e2e/mutter_support.rs", ("mutter",)),
            ("tests/e2e/x11_support.rs", ("x11", "xorg")),
            ("tests/e2e/support.rs", scope.ALL_E2E_DESKTOPS),
        ]
        for path, desktops in rust_cases:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertEqual(enabled_jobs(result), {"linux", "e2e"})
                self.assertEqual(result.e2e_desktops, desktops)

    def test_unknown_paths_fail_safe_to_all_jobs(self) -> None:
        unknowns = [
            "flake.nix",
            "pkg/PKGBUILD",
            ".github/workflows/release.yml",
            "crates/dsplr-new/src/lib.rs",
            "apps/dsplr-daemon/src/main.rs",
            "tests/e2e/unknown.dat",
        ]
        for path in unknowns:
            with self.subTest(path=path):
                result = scope.compute_scope("pull_request", [path])
                self.assertFullRun(result)

    def test_empty_diff_and_missing_diff_fail_safe(self) -> None:
        empty = scope.compute_scope("pull_request", [])
        self.assertTrue(empty.full_run)
        self.assertFullRun(empty)
        self.assertIn("empty diff", empty.full_run_reason or "")

        missing = scope.compute_scope("pull_request", None)
        self.assertTrue(missing.full_run)
        self.assertFullRun(missing)

    def test_multiple_files_take_union_in_canonical_order(self) -> None:
        result = scope.compute_scope(
            "pull_request",
            [
                "docs/backlog/README.md",
                "deny.toml",
                "crates/dsplr-backend/src/randr/plan.rs",
                "tests/e2e/headless-sway.sh",
            ],
        )
        self.assertEqual(
            enabled_jobs(result),
            CRATE_SOURCE | {"deny", "e2e"},
        )
        self.assertFalse(result.jobs["audit"])
        self.assertEqual(result.e2e_desktops, ("sway", "x11", "xorg", "gui"))

    def test_every_tracked_file_has_explicit_rule(self) -> None:
        proc = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            errors="surrogateescape",
            check=True,
        )
        tracked = [path for path in proc.stdout.split("\0") if path]
        self.assertTrue(tracked)
        for path in tracked:
            decision = scope.classify_file(path)
            self.assertNotIn(
                "unrecognized",
                decision.reason,
                f"tracked file {path!r} fell through to fail-safe: {decision.reason}",
            )

    def test_full_scope_summary_omits_empty_changed_files_section(self) -> None:
        result = scope.make_full_scope(
            reason="full run on push",
            changed_files=["crates/dsplr-model/src/lib.rs"],
        )
        summary = scope.render_scope_summary(result)
        self.assertNotIn("### Changed Files", summary)
        self.assertNotIn("<details>", summary)

    def test_e2e_matrix_json_matches_expected_entries(self) -> None:
        full = scope.compute_scope("push", None)
        outputs = full.github_outputs()
        raw = outputs["e2e_matrix"]
        self.assertNotIn("\n", raw)
        parsed = json.loads(raw)
        self.assertEqual(parsed, EXPECTED_E2E_ENTRIES)

        # Single-desktop subset preserves exact dictionary shape.
        gui_only = scope.compute_scope("pull_request", ["crates/dsplr-gui/src/lib.rs"])
        parsed_gui = json.loads(gui_only.github_outputs()["e2e_matrix"])
        self.assertEqual(parsed_gui, [EXPECTED_E2E_ENTRIES[-1]])


class CliAndGitIntegrationTest(unittest.TestCase):
    def test_non_pr_events_output_everything_true(self) -> None:
        # Pushes to main, tags and manual runs take this path.
        for event in ("push", "workflow_dispatch"):
            with self.subTest(event=event), tempfile.TemporaryDirectory() as tmp:
                out_file = Path(tmp) / "output.txt"
                env = {
                    **os.environ,
                    "EVENT_NAME": event,
                    "BASE_SHA": "",
                    "HEAD_SHA": "",
                    "GITHUB_OUTPUT": str(out_file),
                }
                env.pop("GITHUB_STEP_SUMMARY", None)
                proc = subprocess.run(
                    [sys.executable, str(SCOPE_SCRIPT)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(proc.returncode, 0, proc.stderr)
                kv = dict(
                    line.split("=", 1)
                    for line in out_file.read_text(encoding="utf-8").splitlines()
                )
                self.assertEqual(json.loads(kv.pop("e2e_matrix")), EXPECTED_E2E_ENTRIES)
                self.assertEqual(
                    kv,
                    {
                        "linux": "true",
                        "package": "true",
                        "e2e": "true",
                        "deny": "true",
                        "audit": "true",
                    },
                )

    def test_cli_writes_github_output_and_summary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_file = Path(tmp) / "output.txt"
            sum_file = Path(tmp) / "summary.md"
            env = {
                **os.environ,
                "GITHUB_OUTPUT": str(out_file),
                "GITHUB_STEP_SUMMARY": str(sum_file),
            }
            proc = subprocess.run(
                [
                    sys.executable,
                    str(SCOPE_SCRIPT),
                    "--event",
                    "pull_request",
                    "--files",
                    "crates/dsplr-backend/src/kde/plan.rs",
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            kv = dict(
                line.split("=", 1)
                for line in out_file.read_text(encoding="utf-8").splitlines()
            )
            self.assertEqual(kv["linux"], "true")
            self.assertEqual(kv["package"], "true")
            self.assertEqual(kv["deny"], "false")
            self.assertEqual(kv["audit"], "false")
            self.assertEqual(kv["e2e"], "true")
            matrix = json.loads(kv["e2e_matrix"])
            self.assertEqual([m["desktop"] for m in matrix], ["kwin"])

            summary = sum_file.read_text(encoding="utf-8")
            self.assertIn("## CI Scope", summary)
            self.assertIn("| cargo-deny, in `linux` | Skip |", summary)
            self.assertIn("| `kwin` | Run |", summary)
            self.assertIn("| `sway` | Skip |", summary)

    def test_git_diff_handles_renames_as_both_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            git_env = {
                **os.environ,
                "GIT_AUTHOR_NAME": "Test",
                "GIT_AUTHOR_EMAIL": "test@example.com",
                "GIT_COMMITTER_NAME": "Test",
                "GIT_COMMITTER_EMAIL": "test@example.com",
            }

            def git(*args: str) -> str:
                res = subprocess.run(
                    ["git", *args],
                    cwd=repo,
                    env=git_env,
                    capture_output=True,
                    text=True,
                    check=True,
                )
                return res.stdout.strip()

            git("init", "-b", "main")
            (repo / "crates/dsplr-backend/src/randr").mkdir(parents=True)
            (repo / "crates/dsplr-backend/src/randr/old.rs").write_text("fn a() {}\n")
            git("add", ".")
            git("commit", "-m", "base")
            base_sha = git("rev-parse", "HEAD")

            git("checkout", "-b", "pr")
            (repo / "docs").mkdir()
            git("mv", "crates/dsplr-backend/src/randr/old.rs", "docs/moved.md")
            git("commit", "-m", "move file out of randr")
            head_sha = git("rev-parse", "HEAD")

            cwd = os.getcwd()
            try:
                os.chdir(repo)
                files, err = scope.git_changed_files(base_sha, head_sha)
            finally:
                os.chdir(cwd)

            self.assertIsNone(err)
            self.assertEqual(
                set(files or []),
                {"crates/dsplr-backend/src/randr/old.rs", "docs/moved.md"},
            )

    def test_git_diff_oserror_returns_fail_safe(self) -> None:
        with mock.patch.object(
            scope.subprocess, "run", side_effect=OSError("git not found")
        ):
            files, err = scope.git_changed_files("abc123", "def456")
        self.assertIsNone(files)
        self.assertIsNotNone(err)
        self.assertIn("fail-safe", err or "")


def _unquote_yaml_scalar(val: str) -> str:
    if len(val) >= 2 and val[0] == val[-1] and val[0] in ("'", '"'):
        return val[1:-1]
    return val


def parse_workflow_jobs_stdlib(text: str) -> dict[str, dict]:
    """Parse the `jobs:` section of ci.yml using Python stdlib only."""
    jobs: dict[str, dict] = {}
    in_jobs = False
    current_job: str | None = None
    section: str | None = None
    multiline_if: list[str] | None = None
    run_key_indent: int | None = None
    run_block_indent: int | None = None
    run_block_lines: list[str] | None = None

    def flush_multiline_if() -> None:
        nonlocal multiline_if
        if multiline_if is not None and current_job is not None:
            jobs[current_job]["if"] = " ".join(multiline_if)
            multiline_if = None

    def flush_run_block() -> None:
        nonlocal run_key_indent, run_block_indent, run_block_lines
        if run_block_lines is not None and current_job is not None:
            jobs[current_job]["runs"].append("\n".join(run_block_lines))
            run_key_indent = None
            run_block_indent = None
            run_block_lines = None

    for raw_line in text.splitlines():
        stripped = raw_line.strip()
        indent = len(raw_line) - len(raw_line.lstrip(" "))

        if run_block_lines is not None:
            if not stripped:
                run_block_lines.append("")
                continue
            assert run_key_indent is not None
            if run_block_indent is None:
                if indent > run_key_indent:
                    run_block_indent = indent
                else:
                    flush_run_block()
            if run_block_lines is not None:
                assert run_block_indent is not None
                if indent >= run_block_indent:
                    run_block_lines.append(raw_line[run_block_indent:])
                    continue
                flush_run_block()

        if not stripped or stripped.startswith("#"):
            continue

        if multiline_if is not None:
            if indent >= 6:
                multiline_if.append(stripped)
                continue
            flush_multiline_if()

        if indent == 0:
            in_jobs = stripped == "jobs:"
            current_job = None
            section = None
            continue

        if not in_jobs:
            continue

        if indent == 2 and stripped.endswith(":"):
            current_job = stripped[:-1]
            jobs[current_job] = {
                "outputs": {},
                "needs": None,
                "if": None,
                "name": None,
                "runs": [],
            }
            section = None
            continue

        if current_job is None:
            continue

        job = jobs[current_job]

        if indent == 4:
            section = None
            key, sep, val = stripped.partition(":")
            if not sep:
                continue
            val = val.strip()
            if key == "name":
                job[key] = _unquote_yaml_scalar(val)
            elif key == "if":
                if val in ("", ">", ">-", "|", "|-"):
                    multiline_if = []
                else:
                    job["if"] = _unquote_yaml_scalar(val)
            elif key == "needs":
                if val:
                    if val.startswith("[") and val.endswith("]"):
                        job["needs"] = [
                            _unquote_yaml_scalar(item.strip())
                            for item in val[1:-1].split(",")
                            if item.strip()
                        ]
                    else:
                        job["needs"] = _unquote_yaml_scalar(val)
                else:
                    job["needs"] = []
                    section = "needs"
            elif key == "outputs":
                section = "outputs"
            elif key == "steps":
                section = "steps"
            continue

        if indent == 6:
            if section == "outputs" and ":" in stripped:
                out_key, _, out_val = stripped.partition(":")
                job["outputs"][out_key.strip()] = out_val.strip()
            elif section == "needs" and stripped.startswith("- "):
                assert isinstance(job["needs"], list)
                job["needs"].append(_unquote_yaml_scalar(stripped[2:].strip()))
            elif section == "steps" and stripped.startswith("- run:"):
                run_val = stripped[len("- run:") :].strip()
                if run_val in ("", "|", "|-", ">", ">-"):
                    run_key_indent = 6
                    run_block_lines = []
                    run_block_indent = None
                else:
                    job["runs"].append(run_val)
            continue

        if indent == 8 and section == "steps" and stripped.startswith("run:"):
            run_val = stripped[len("run:") :].strip()
            if run_val in ("", "|", "|-", ">", ">-"):
                run_key_indent = 8
                run_block_lines = []
                run_block_indent = None
            else:
                job["runs"].append(run_val)

    flush_run_block()
    flush_multiline_if()
    return jobs


class WorkflowWiringTest(unittest.TestCase):
    def assert_workflow_jobs_valid(self, jobs: dict, job_runs: dict[str, list[str]]) -> None:
        self.assertEqual(list(scope.ALL_JOBS), JOBS)
        self.assertEqual(list(scope.LINUX_CHECKS), LINUX_CHECKS)

        # `changes` exposes every output produced by scope-pr.py, each under
        # its own name.
        expected_outputs = {
            key: f"${{{{ steps.scope.outputs.{key} }}}}"
            for key in [*scope.JOB_OUTPUT_KEYS.values(), "e2e_matrix"]
        }
        self.assertEqual(jobs["changes"]["outputs"], expected_outputs)

        # Every downstream job depends on `changes` and gates on its output.
        for job in JOBS:
            self.assertIn(job, jobs)
            self.assertEqual(jobs[job]["needs"], "changes")
            out_key = scope.JOB_OUTPUT_KEYS[job]
            self.assertEqual(
                jobs[job]["if"],
                f"needs.changes.outputs.{out_key} == 'true'",
            )

        # Final `ci` summary gate job checks `changes`, every scoped job and
        # the event-gated packaging jobs. Those skip on pull requests by
        # design rather than by `changes`' outputs, so they are not in JOBS;
        # the guard step in `ci` keeps the same set apart, and the outputs
        # that choose checks of `linux` rather than jobs.
        event_gated = ["preflight", "build", "smoke-cross", "rehearse-release"]
        ci_job = jobs["ci"]
        self.assertEqual(ci_job["name"], "CI")
        self.assertEqual(ci_job["if"], "${{ !cancelled() }}")
        self.assertEqual(ci_job["needs"], ["changes", *JOBS, *event_gated])
        for name, expected in (
            ("by_event", set(event_gated)),
            ("linux_checks", set(LINUX_CHECKS)),
        ):
            guard_sets = [
                ast.literal_eval(line.split("=", 1)[1].strip())
                for run in job_runs["ci"]
                for line in run.splitlines()
                if line.strip().startswith(f"{name} =")
            ]
            self.assertEqual(guard_sets, [expected], name)

        # Release pipeline jobs, dependency wiring, and tag/event guards.
        tag_only = "startsWith(github.ref, 'refs/tags/v')"
        before_release = [*JOBS, "build", "smoke-cross"]
        expected_release_jobs = {
            "preflight": (
                None,
                "github.event_name != 'pull_request'",
            ),
            "build": (
                ["preflight", "linux"],
                "github.event_name != 'pull_request'",
            ),
            "smoke-cross": (
                ["build"],
                None,
            ),
            "github-release": (
                before_release,
                tag_only,
            ),
            "publish-crates": (
                [*before_release, "github-release"],
                tag_only,
            ),
            "aur-bin": (
                ["publish-crates"],
                f"{tag_only} && !contains(github.ref_name, '-')",
            ),
            "rehearse-release": (
                ["linux"],
                "github.ref == 'refs/heads/main'",
            ),
            "tag-release-status": (
                [
                    "ci",
                    "preflight",
                    "build",
                    "smoke-cross",
                    "github-release",
                    "publish-crates",
                    "aur-bin",
                ],
                "always() && github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')",
            ),
        }
        for job_id, (expected_needs, expected_if) in expected_release_jobs.items():
            self.assertIn(job_id, jobs, f"missing release job {job_id!r}")
            self.assertEqual(
                jobs[job_id].get("needs"),
                expected_needs,
                f"unexpected needs for release job {job_id!r}",
            )
            actual_if = jobs[job_id].get("if")
            if expected_if is None:
                self.assertIsNone(
                    actual_if,
                    f"expected no `if` guard on release job {job_id!r}",
                )
            else:
                normalized = " ".join(str(actual_if).split())
                self.assertEqual(
                    normalized,
                    expected_if,
                    f"unexpected `if` guard on release job {job_id!r}",
                )

        # No job in ci.yml may silently bypass scoping or release wiring checks.
        self.assertEqual(
            set(jobs.keys()),
            {"changes", "ci", *JOBS, *expected_release_jobs},
            "unexpected or missing job(s) in ci.yml",
        )

        self.assertIn(
            "python3 .github/scripts/test-scope-pr.py",
            job_runs["changes"],
        )

    def test_linux_job_runs_each_of_its_checks(self) -> None:
        # A step skipped inside `linux` shows in no verdict, so what decides
        # whether each one runs is spelled out here: a misspelled id or
        # output, or a dropped input, would leave a check out with `CI` green.
        text = (REPO_ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        linux = text.split("\n  linux:\n", 1)[1].split("\n  package:\n", 1)[0]
        self.assertNotIn("continue-on-error", linux)

        steps = [
            dict(re.findall(r"^(?: {6}- | {8})([\w-]+): (.+)$", step, re.MULTILINE))
            for step in re.split(r"\n(?= {6}- )", linux.split("\n    steps:\n", 1)[1])
        ]
        after_setup = "${{ !cancelled() && steps.checks.outputs.setup-ok == 'true' }}"
        self.assertEqual(
            [
                (
                    step.get("name") or step["uses"].split("@")[0],
                    step.get("id"),
                    step.get("if"),
                )
                for step in steps
            ],
            [
                ("actions/checkout", None, None),
                # Before rust-checks, so its test run is guarded too.
                ("Mark the start for the leak guard", None, None),
                ("kryptic-sh/actions/rust-checks", "checks", None),
                (
                    "Build dsplr, run it, and generate its completions and man pages",
                    None,
                    after_setup,
                ),
                ("No test writes real user state", None, after_setup),
                (
                    "actions/upload-artifact",
                    None,
                    "github.event_name != 'pull_request'",
                ),
            ],
        )
        self.assertEqual(steps[1]["run"], 'touch "$RUNNER_TEMP/leak-marker"')

        rust_checks = linux.split("- id: checks\n", 1)[1].split("\n      - ", 1)[0]
        self.assertEqual(
            dict(re.findall(r"^ {10}([\w-]+): (.+)$", rust_checks, re.MULTILINE)),
            {
                "all-features": "'true'",
                "extra-clippy-args": "--all-features",
                "nextest-args": "--no-fail-fast --no-tests=warn",
                "fmt": "'true'",
                "fmt-alias": "fmtv",
                "machete": "'true'",
                "deny": "${{ needs.changes.outputs.deny != 'false' }}",
                "audit": "${{ needs.changes.outputs.audit != 'false' }}",
            },
        )

    def test_ci_yml_wiring_with_stdlib_parser(self) -> None:
        ci_path = REPO_ROOT / ".github/workflows/ci.yml"
        text = ci_path.read_text(encoding="utf-8")
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        self.assert_workflow_jobs_valid(jobs, job_runs)

    def test_ci_yml_valid_yaml_when_pyyaml_installed(self) -> None:
        try:
            import yaml
        except ImportError:
            self.skipTest("PyYAML not installed")

        ci_path = REPO_ROOT / ".github/workflows/ci.yml"
        data = yaml.safe_load(ci_path.read_text(encoding="utf-8"))
        jobs = data["jobs"]
        job_runs = {
            job_id: [
                step.get("run", "").strip()
                for step in job_data.get("steps", [])
                if isinstance(step, dict) and "run" in step
            ]
            for job_id, job_data in jobs.items()
        }
        self.assert_workflow_jobs_valid(jobs, job_runs)

    def test_workflow_wiring_guard_rejects_broken_release_config(self) -> None:
        ci_path = REPO_ROOT / ".github/workflows/ci.yml"
        text = ci_path.read_text(encoding="utf-8")

        # Dropping a release job must fail wiring validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        del jobs["aur-bin"]
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)

        # Weakening the tag guard on github-release must fail validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        jobs["github-release"]["if"] = "github.event_name == 'push'"
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)

        # A publish job that stops waiting for a check job must fail validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        jobs["publish-crates"]["needs"].remove("e2e")
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)

        # Adding an unwired job to ci.yml must fail validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        jobs["unwired-extra"] = {
            "outputs": {},
            "needs": None,
            "if": None,
            "name": "unwired",
            "runs": [],
        }
        job_runs["unwired-extra"] = []
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)


if __name__ == "__main__":
    unittest.main(verbosity=2)
