#!/usr/bin/env python3
"""Unit and integration tests for .github/scripts/scope-pr.py."""

from __future__ import annotations

import glob
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib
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


def enabled_jobs(result) -> set[str]:
    return {job for job, run in result.jobs.items() if run}


class ScopeRulesTest(unittest.TestCase):
    def assertFullRun(self, result) -> None:
        self.assertEqual(enabled_jobs(result), set(scope.ALL_JOBS))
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
            "docs/backlog.md",
            "docs/plan/10-ci-and-release.md",
            "CHANGELOG.md",
            ".editorconfig",
            ".gitattributes",
            ".gitignore",
            ".github/CODEOWNERS",
            ".github/PULL_REQUEST_TEMPLATE.md",
            ".github/ISSUE_TEMPLATE/bug_report.md",
            ".github/dependabot.yml",
            ".github/workflows/cron.yml",
        ]
        result = scope.compute_scope("pull_request", docs_files)
        self.assertFalse(result.full_run)
        self.assertEqual(enabled_jobs(result), set())
        self.assertEqual(result.e2e_desktops, ())
        self.assertEqual(result.e2e_matrix(), [])

        summary = scope.render_scope_summary(result)
        for job in scope.ALL_JOBS:
            self.assertIn(f"| `{job}` | Skip |", summary)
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
                self.assertIn("| `fmt` | Skip |", summary)
                self.assertIn("| `smoke` | Skip |", summary)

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
        for job in scope.ALL_JOBS:
            self.assertIn(f"| `{job}` | Skip |", summary)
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
            ("rustfmt.toml", {"fmt"}),
            ("clippy.toml", {"clippy"}),
            ("deny.toml", {"deny"}),
            (".config/nextest.toml", {"test", "leak-guard"}),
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
        self.assertEqual(enabled_jobs(gui_manifest), set(scope.ALL_JOBS))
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
                    enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS) | {"e2e"}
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
                    enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS) | {"e2e"}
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
                    enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS) | {"e2e"}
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
                    enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS) | {"e2e"}
                )
                self.assertEqual(result.e2e_desktops, desktops)

    def test_backend_fixtures_skip_e2e(self) -> None:
        result = scope.compute_scope(
            "pull_request",
            ["crates/dsplr-backend/tests/fixtures/hyprland/monitors-all.json"],
        )
        self.assertEqual(enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS))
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
                    enabled_jobs(result), set(scope.CRATE_SOURCE_JOBS) | {"e2e"}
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
                self.assertEqual(
                    enabled_jobs(result), set(scope.RUST_CORE_JOBS) | {"e2e"}
                )
                self.assertFalse(result.jobs["smoke"])
                self.assertFalse(result.jobs["package"])
                self.assertFalse(result.jobs["deny"])
                self.assertFalse(result.jobs["audit"])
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
                "docs/backlog.md",
                "deny.toml",
                "crates/dsplr-backend/src/randr/plan.rs",
                "tests/e2e/headless-sway.sh",
            ],
        )
        self.assertEqual(
            enabled_jobs(result),
            set(scope.CRATE_SOURCE_JOBS) | {"deny", "e2e"},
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


class GateEvaluationTest(unittest.TestCase):
    def make_needs(
        self,
        *,
        changes_result: str = "success",
        scheduled: dict[str, bool] | None = None,
        results: dict[str, str] | None = None,
        e2e_desktops: list[str] | None = None,
    ) -> dict:
        sched = {job: True for job in scope.ALL_JOBS}
        if scheduled:
            sched.update(scheduled)
        outputs = {
            scope.JOB_OUTPUT_KEYS[job]: ("true" if sched[job] else "false")
            for job in scope.ALL_JOBS
        }
        desktops = (
            e2e_desktops
            if e2e_desktops is not None
            else (list(scope.ALL_E2E_DESKTOPS) if sched["e2e"] else [])
        )
        outputs["e2e_matrix"] = json.dumps([{"desktop": d} for d in desktops])

        needs: dict = {
            "changes": {"result": changes_result, "outputs": outputs},
        }
        for job in scope.ALL_JOBS:
            default_res = "success" if sched[job] else "skipped"
            res = results.get(job, default_res) if results else default_res
            needs[job] = {"result": res, "outputs": {}}
        return needs

    def test_all_green_passes(self) -> None:
        ok, summary = scope.evaluate_gate(self.make_needs())
        self.assertTrue(ok)
        self.assertIn("**Overall:** PASS", summary)

    def test_intentionally_skipped_jobs_pass(self) -> None:
        needs = self.make_needs(
            scheduled={"deny": False, "audit": False, "e2e": True},
            e2e_desktops=["sway", "gui"],
        )
        ok, summary = scope.evaluate_gate(needs)
        self.assertTrue(ok)
        self.assertIn("intentionally skipped", summary)
        self.assertIn("e2e (sway, gui)", summary)

    def test_docs_only_all_skipped_passes(self) -> None:
        needs = self.make_needs(scheduled={job: False for job in scope.ALL_JOBS})
        ok, summary = scope.evaluate_gate(needs)
        self.assertTrue(ok)
        self.assertIn("**Overall:** PASS", summary)

    def test_changes_failure_fails_gate(self) -> None:
        needs = self.make_needs(
            changes_result="failure",
            results={job: "skipped" for job in scope.ALL_JOBS},
        )
        ok, summary = scope.evaluate_gate(needs)
        self.assertFalse(ok)
        self.assertIn("**Overall:** FAIL", summary)

    def test_downstream_failure_or_cancellation_fails_gate(self) -> None:
        for bad_result in ("failure", "cancelled"):
            with self.subTest(bad_result=bad_result):
                needs = self.make_needs(results={"clippy": bad_result})
                ok, summary = scope.evaluate_gate(needs)
                self.assertFalse(ok)
                self.assertIn(f"FAIL ({bad_result})", summary)

    def test_scheduled_job_unexpectedly_skipped_fails_gate(self) -> None:
        needs = self.make_needs(
            scheduled={"test": True},
            results={"test": "skipped"},
        )
        ok, summary = scope.evaluate_gate(needs)
        self.assertFalse(ok)
        self.assertIn("FAIL (skipped when scheduled to run)", summary)

    def test_missing_job_in_needs_fails_gate(self) -> None:
        needs = self.make_needs()
        del needs["smoke"]
        ok, _ = scope.evaluate_gate(needs)
        self.assertFalse(ok)

    def test_unscheduled_job_failure_fails_gate(self) -> None:
        needs = self.make_needs(
            scheduled={"deny": False},
            results={"deny": "failure"},
        )
        ok, _ = scope.evaluate_gate(needs)
        self.assertFalse(ok)


class CliAndGitIntegrationTest(unittest.TestCase):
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
            self.assertEqual(kv["fmt"], "true")
            self.assertEqual(kv["clippy"], "true")
            self.assertEqual(kv["package"], "true")
            self.assertEqual(kv["deny"], "false")
            self.assertEqual(kv["audit"], "false")
            self.assertEqual(kv["e2e"], "true")
            matrix = json.loads(kv["e2e_matrix"])
            self.assertEqual([m["desktop"] for m in matrix], ["kwin"])

            summary = sum_file.read_text(encoding="utf-8")
            self.assertIn("## CI Scope", summary)
            self.assertIn("| `deny` | Skip |", summary)
            self.assertIn("| `kwin` | Run |", summary)
            self.assertIn("| `sway` | Skip |", summary)

    def test_cli_gate_exit_codes(self) -> None:
        good_needs = GateEvaluationTest().make_needs(scheduled={"deny": False})
        bad_needs = GateEvaluationTest().make_needs(results={"e2e": "failure"})
        for payload, expected_rc in ((good_needs, 0), (bad_needs, 1)):
            with tempfile.TemporaryDirectory() as tmp:
                sum_file = Path(tmp) / "summary.md"
                env = {
                    **os.environ,
                    "NEEDS_JSON": json.dumps(payload),
                    "GITHUB_STEP_SUMMARY": str(sum_file),
                }
                proc = subprocess.run(
                    [sys.executable, str(SCOPE_SCRIPT), "--gate"],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(proc.returncode, expected_rc, proc.stderr)
                self.assertTrue(sum_file.read_text(encoding="utf-8").startswith("## CI Summary"))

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


def workspace_publishable_deps(repo_root: Path = REPO_ROOT) -> dict[str, set[str]]:
    """Return `{crate_name: internal_dep_names}` for all publishable workspace crates."""
    root = tomllib.loads((repo_root / "Cargo.toml").read_text(encoding="utf-8"))
    ws = root.get("workspace", {})
    ws_deps = ws.get("dependencies", {})

    raw_members: dict[str, set[str]] = {}
    for pattern in ws.get("members", []):
        for match in sorted(glob.glob(str(repo_root / pattern))):
            manifest = Path(match) / "Cargo.toml"
            if not manifest.is_file():
                continue
            data = tomllib.loads(manifest.read_text(encoding="utf-8"))
            pkg = data.get("package", {})
            publish = pkg.get("publish", True)
            if publish is False or publish == []:
                continue

            deps: set[str] = set()
            dep_tables: list[dict] = [
                data.get("dependencies", {}),
                data.get("build-dependencies", {}),
            ]
            for target_cfg in data.get("target", {}).values():
                if isinstance(target_cfg, dict):
                    dep_tables.append(target_cfg.get("dependencies", {}))
                    dep_tables.append(target_cfg.get("build-dependencies", {}))

            for table in dep_tables:
                if not isinstance(table, dict):
                    continue
                for key, spec in table.items():
                    dep_name = key
                    if isinstance(spec, dict):
                        if "package" in spec:
                            dep_name = spec["package"]
                        elif spec.get("workspace") is True:
                            ws_entry = ws_deps.get(key)
                            if isinstance(ws_entry, dict) and "package" in ws_entry:
                                dep_name = ws_entry["package"]
                    deps.add(dep_name)

            raw_members[pkg["name"]] = deps

    member_names = set(raw_members.keys())
    return {
        name: deps & member_names for name, deps in raw_members.items()
    }


def extract_publish_order(runs: list[str]) -> list[str]:
    """Extract the `ORDER="..."` crate list from `publish-crates` run scripts."""
    for script in runs:
        match = re.search(r'^ORDER="([^"]+)"$', script, flags=re.MULTILINE)
        if match:
            return match.group(1).split()
    raise AssertionError('could not find ORDER="..." in publish-crates steps')


def validate_publish_order(
    order: list[str], publishable_deps: dict[str, set[str]]
) -> None:
    """Assert `order` lists every publishable crate once, in topological order."""
    if len(order) != len(set(order)):
        raise AssertionError(f"duplicate crate in publish ORDER: {order}")
    missing = sorted(set(publishable_deps) - set(order))
    extra = sorted(set(order) - set(publishable_deps))
    if missing or extra:
        raise AssertionError(
            f"publish ORDER mismatch: missing={missing}, extra={extra}"
        )
    index = {crate: pos for pos, crate in enumerate(order)}
    for crate, deps in sorted(publishable_deps.items()):
        for dep in sorted(deps):
            if index[dep] >= index[crate]:
                raise AssertionError(
                    f"topological order violation: `{crate}` (pos {index[crate]}) "
                    f"depends on `{dep}` (pos {index[dep]})"
                )


class WorkflowWiringTest(unittest.TestCase):
    def assert_workflow_jobs_valid(self, jobs: dict, job_runs: dict[str, list[str]]) -> None:
        # `changes` exposes every output produced by scope-pr.py.
        expected_outputs = set(scope.JOB_OUTPUT_KEYS.values()) | {"e2e_matrix"}
        self.assertEqual(set(jobs["changes"]["outputs"].keys()), expected_outputs)

        # Every downstream job depends on `changes` and gates on its output.
        for job in scope.ALL_JOBS:
            self.assertIn(job, jobs)
            self.assertEqual(jobs[job]["needs"], "changes")
            out_key = scope.JOB_OUTPUT_KEYS[job]
            self.assertEqual(
                jobs[job]["if"],
                f"needs.changes.outputs.{out_key} == 'true'",
            )

        # Final `ci` summary gate job checks `changes` and every downstream job.
        ci_job = jobs["ci"]
        self.assertEqual(ci_job["name"], "CI")
        self.assertEqual(ci_job["if"], "always()")
        self.assertEqual(ci_job["needs"], ["changes", *scope.ALL_JOBS])

        # Release pipeline jobs, dependency wiring, and tag/event guards.
        expected_release_jobs = {
            "build": (
                ["test", "smoke"],
                "github.event_name != 'pull_request'",
            ),
            "smoke-cross": (
                ["build"],
                None,
            ),
            "publish-github-release": (
                ["ci", "build", "smoke-cross"],
                "startsWith(github.ref, 'refs/tags/v') && "
                "(github.event_name == 'push' || github.event_name == 'workflow_dispatch')",
            ),
            "publish-crates": (
                ["publish-github-release"],
                None,
            ),
            "aur-bin": (
                ["publish-github-release"],
                None,
            ),
            "tag-release-status": (
                [
                    "ci",
                    "build",
                    "smoke-cross",
                    "publish-github-release",
                    "publish-crates",
                    "aur-bin",
                ],
                "always() && github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')",
            ),
        }
        for job_id, (expected_needs, expected_if) in expected_release_jobs.items():
            self.assertIn(job_id, jobs, f"missing release job {job_id!r}")
            self.assertEqual(
                jobs[job_id]["needs"],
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
            {"changes", "ci", *scope.ALL_JOBS, *expected_release_jobs},
            "unexpected or missing job(s) in ci.yml",
        )

        # `publish-crates` ORDER matches every publishable crate in topo order.
        order = extract_publish_order(job_runs["publish-crates"])
        validate_publish_order(order, workspace_publishable_deps())

        self.assertIn(
            "python3 .github/scripts/test-scope-pr.py",
            job_runs["changes"],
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

    def test_publish_order_validator_catches_drift_and_cycles(self) -> None:
        deps = {
            "a": set(),
            "b": {"a"},
            "c": {"a", "b"},
        }
        validate_publish_order(["a", "b", "c"], deps)

        with self.assertRaisesRegex(AssertionError, "missing"):
            validate_publish_order(["a", "b"], deps)
        with self.assertRaisesRegex(AssertionError, "extra"):
            validate_publish_order(["a", "b", "c", "d"], deps)
        with self.assertRaisesRegex(AssertionError, "duplicate"):
            validate_publish_order(["a", "a", "b", "c"], deps)
        with self.assertRaisesRegex(AssertionError, "topological order violation"):
            validate_publish_order(["a", "c", "b"], deps)

    def test_workflow_wiring_guard_rejects_broken_release_config(self) -> None:
        ci_path = REPO_ROOT / ".github/workflows/ci.yml"
        text = ci_path.read_text(encoding="utf-8")

        # Dropping a release job must fail wiring validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        del jobs["aur-bin"]
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)

        # Weakening the tag guard on publish-github-release must fail validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        jobs["publish-github-release"]["if"] = "github.event_name == 'push'"
        with self.assertRaises(AssertionError):
            self.assert_workflow_jobs_valid(jobs, job_runs)

        # Breaking `ORDER` in publish-crates must fail validation.
        jobs = parse_workflow_jobs_stdlib(text)
        job_runs = {job_id: data["runs"] for job_id, data in jobs.items()}
        job_runs["publish-crates"] = ['ORDER="dsplr dsplr-model"']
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
