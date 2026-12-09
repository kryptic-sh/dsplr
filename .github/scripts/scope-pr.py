#!/usr/bin/env python3
"""Scope pull request CI jobs to what the changed files actually need.

No third-party dependencies: Python 3 standard library only.

Modes:
  default (no --gate):
    Computes which jobs and e2e desktop matrix entries need to run, writes
    key=value pairs to $GITHUB_OUTPUT (when set), and appends a human-readable
    explanation to $GITHUB_STEP_SUMMARY (when set).
  --gate:
    Reads GitHub Actions `toJSON(needs)` from $NEEDS_JSON (or --needs-json),
    writes the final CI summary table to $GITHUB_STEP_SUMMARY (when set), and
    exits 0 iff `changes` succeeded and every downstream job either succeeded
    or was intentionally skipped because `changes` set its output to `false`.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import os
import subprocess
import sys
from typing import Any, Iterable

# Canonical job order (excluding `changes` and the final `ci` summary gate).
ALL_JOBS: tuple[str, ...] = (
    "fmt",
    "clippy",
    "machete",
    "deny",
    "audit",
    "test",
    "leak-guard",
    "smoke",
    "package",
    "e2e",
)

NON_E2E_JOBS: tuple[str, ...] = tuple(j for j in ALL_JOBS if j != "e2e")
ALL_NON_E2E_JOBS: frozenset[str] = frozenset(NON_E2E_JOBS)

RUST_CORE_JOBS: frozenset[str] = frozenset(
    {"fmt", "clippy", "machete", "test", "leak-guard"}
)
CRATE_SOURCE_JOBS: frozenset[str] = RUST_CORE_JOBS | {"smoke", "package"}
CRATE_MANIFEST_JOBS: frozenset[str] = CRATE_SOURCE_JOBS | {"deny", "audit"}

# Map job id -> `changes` output key (hyphens normalized to underscores).
JOB_OUTPUT_KEYS: dict[str, str] = {
    job: job.replace("-", "_") for job in ALL_JOBS
}

# Single source of truth for the e2e matrix entries consumed by ci.yml.
E2E_MATRIX_ENTRIES: tuple[dict[str, str], ...] = (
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
)

ALL_E2E_DESKTOPS: tuple[str, ...] = tuple(
    entry["desktop"] for entry in E2E_MATRIX_ENTRIES
)
ALL_E2E: frozenset[str] = frozenset(ALL_E2E_DESKTOPS)

GLOBAL_TRIGGER_FILES: frozenset[str] = frozenset(
    {
        ".github/workflows/ci.yml",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    }
)

# Package/release metadata: `README.md` is bundled into `.crate` archives
# (`readme.workspace = true`), and `LICENSE` is copied into release tarballs in
# `build` (triggers `package` conservatively).
PACKAGE_META_FILES: frozenset[str] = frozenset(
    {
        "README.md",
        "LICENSE",
    }
)

DOCS_META_FILES: frozenset[str] = frozenset(
    {
        "CHANGELOG.md",
        ".editorconfig",
        ".gitattributes",
        ".gitignore",
        ".github/CODEOWNERS",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/dependabot.yml",
        ".github/workflows/cron.yml",
    }
)

SKIP_REASON_HINTS: dict[str, str] = {
    "fmt": "no Rust files, crate files, or `rustfmt.toml` changed",
    "clippy": "no Rust files, crate files, or `clippy.toml` changed",
    "machete": "no Rust files or crate manifests changed",
    "deny": "no `Cargo.toml`, `Cargo.lock`, or `deny.toml` changed",
    "audit": "no `Cargo.toml` or `Cargo.lock` changed",
    "test": "no Rust files, crate files, or `.config/nextest.toml` changed",
    "leak-guard": "no Rust files, crate files, or `.config/nextest.toml` changed",
    "smoke": "no files under `crates/` or `apps/` changed",
    "package": "no crate files, manifests, `README.md`, or `LICENSE` changed",
    "e2e": "no changed files require desktop e2e runs",
}


@dataclass(frozen=True)
class FileDecision:
    path: str
    jobs: frozenset[str]
    e2e: frozenset[str]
    reason: str


@dataclass(frozen=True)
class ScopeResult:
    full_run: bool
    full_run_reason: str | None
    changed_files: tuple[str, ...]
    jobs: dict[str, bool]
    e2e_desktops: tuple[str, ...]
    job_triggers: dict[str, tuple[str, ...]]
    e2e_triggers: dict[str, tuple[str, ...]]
    decisions: tuple[FileDecision, ...]

    def e2e_matrix(self) -> list[dict[str, str]]:
        selected = set(self.e2e_desktops)
        return [
            dict(entry)
            for entry in E2E_MATRIX_ENTRIES
            if entry["desktop"] in selected
        ]

    def github_outputs(self) -> dict[str, str]:
        outputs: dict[str, str] = {}
        for job in ALL_JOBS:
            outputs[JOB_OUTPUT_KEYS[job]] = "true" if self.jobs[job] else "false"
        outputs["e2e_matrix"] = json.dumps(
            self.e2e_matrix(), separators=(",", ":")
        )
        return outputs


def normalize_path(path: str) -> str:
    while path.startswith("./"):
        path = path[2:]
    return path


def classify_file(raw_path: str) -> FileDecision:
    """Classify a single repository-relative path into required jobs and e2e desktops."""
    path = normalize_path(raw_path)

    # 1. Global triggers -> full suite.
    if path in GLOBAL_TRIGGER_FILES or path.startswith(".github/scripts/"):
        return FileDecision(
            path=path,
            jobs=ALL_NON_E2E_JOBS,
            e2e=ALL_E2E,
            reason="global CI/workspace trigger",
        )

    # 2. Crate package metadata (`README.md`, `LICENSE`) -> `package` only.
    if path in PACKAGE_META_FILES:
        return FileDecision(
            path=path,
            jobs=frozenset({"package"}),
            e2e=frozenset(),
            reason="crate package metadata (`README.md` / `LICENSE`)",
        )

    # 3. Docs, repository metadata, and AUR packaging templates -> no Rust or e2e jobs.
    if (
        path in DOCS_META_FILES
        or path.startswith("docs/")
        or path.startswith(".github/ISSUE_TEMPLATE/")
    ):
        return FileDecision(
            path=path,
            jobs=frozenset(),
            e2e=frozenset(),
            reason="docs/repo-meta only",
        )
    if path.startswith("pkg/aur/"):
        return FileDecision(
            path=path,
            jobs=frozenset(),
            e2e=frozenset(),
            reason="AUR packaging metadata (published on v* tags)",
        )

    # 4. Tool-specific configuration files.
    if path == "rustfmt.toml":
        return FileDecision(
            path=path,
            jobs=frozenset({"fmt"}),
            e2e=frozenset(),
            reason="rustfmt configuration",
        )
    if path == "clippy.toml":
        return FileDecision(
            path=path,
            jobs=frozenset({"clippy"}),
            e2e=frozenset(),
            reason="clippy configuration",
        )
    if path == "deny.toml":
        return FileDecision(
            path=path,
            jobs=frozenset({"deny"}),
            e2e=frozenset(),
            reason="cargo-deny configuration",
        )
    if path == ".config/nextest.toml":
        return FileDecision(
            path=path,
            jobs=frozenset({"test", "leak-guard"}),
            e2e=frozenset(),
            reason="nextest configuration",
        )

    parts = path.split("/")

    # 5. Workspace crates (`crates/<crate>/...`).
    if parts[0] == "crates" and len(parts) >= 3:
        crate = parts[1]
        rel = "/".join(parts[2:])
        is_manifest = rel == "Cargo.toml"
        jobs = CRATE_MANIFEST_JOBS if is_manifest else CRATE_SOURCE_JOBS

        if crate in {"dsplr-model", "dsplr-config", "dsplr-core"}:
            return FileDecision(
                path=path,
                jobs=jobs,
                e2e=ALL_E2E,
                reason=f"shared crate `{crate}`",
            )

        if crate == "dsplr-gui":
            return FileDecision(
                path=path,
                jobs=jobs,
                e2e=frozenset({"gui"}),
                reason="GUI crate `dsplr-gui`",
            )

        if crate == "dsplr-persist":
            if is_manifest:
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=ALL_E2E,
                    reason="`dsplr-persist` manifest",
                )
            if rel.startswith("src/hyprland/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"hyprland"}),
                    reason="Hyprland persistence",
                )
            if rel.startswith("src/sway/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"sway", "gui"}),
                    reason="sway persistence (also exercised by gui)",
                )
            if rel.startswith("src/niri/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"niri"}),
                    reason="niri persistence",
                )
            if rel == "src/login.rs" or rel.startswith("src/login/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"x11", "xorg"}),
                    reason="X11 login persistence",
                )
            return FileDecision(
                path=path,
                jobs=jobs,
                e2e=ALL_E2E,
                reason="shared `dsplr-persist` code",
            )

        if crate == "dsplr-backend":
            if is_manifest:
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=ALL_E2E,
                    reason="`dsplr-backend` manifest",
                )
            if rel.startswith("src/hyprland/") or rel == "tests/hyprland_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"hyprland"}),
                    reason="Hyprland backend",
                )
            if (
                rel.startswith("src/wlr/")
                or rel == "protocols/wlr-output-management-unstable-v1.xml"
            ):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"sway", "niri", "gui", "hyprland"}),
                    reason="wlr backend/protocol",
                )
            if (
                rel.startswith("src/kde/")
                or rel.startswith("protocols/kde-")
                or rel == "tests/kwin_e2e.rs"
            ):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"kwin"}),
                    reason="KDE/KWin backend/protocol",
                )
            if rel.startswith("src/gnome/") or rel == "tests/mutter_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"mutter"}),
                    reason="GNOME/Mutter backend",
                )
            if rel.startswith("src/randr/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"x11", "xorg"}),
                    reason="X11/RandR backend",
                )
            if rel == "tests/x11_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"x11"}),
                    reason="X11 backend e2e test",
                )
            if rel == "tests/xorg_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"xorg"}),
                    reason="Xorg backend e2e test",
                )
            if rel == "protocols/wayland.xml":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"sway", "niri", "gui", "hyprland", "kwin"}),
                    reason="Wayland core protocol",
                )
            if rel == "tests/sway_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"sway"}),
                    reason="sway backend e2e test",
                )
            if rel == "tests/niri_e2e.rs":
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"niri"}),
                    reason="niri backend e2e test",
                )
            if rel.startswith("tests/fixtures/"):
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset(),
                    reason="backend unit-test fixture",
                )
            return FileDecision(
                path=path,
                jobs=jobs,
                e2e=ALL_E2E,
                reason="shared `dsplr-backend` code",
            )

        return FileDecision(
            path=path,
            jobs=ALL_NON_E2E_JOBS,
            e2e=ALL_E2E,
            reason=f"unrecognized crate `{crate}` (fail-safe)",
        )

    # 6. Workspace apps (`apps/<app>/...`).
    if parts[0] == "apps" and len(parts) >= 3:
        app = parts[1]
        rel = "/".join(parts[2:])
        is_manifest = rel == "Cargo.toml"
        jobs = CRATE_MANIFEST_JOBS if is_manifest else CRATE_SOURCE_JOBS

        if app == "dsplr":
            if is_manifest:
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=ALL_E2E,
                    reason="`dsplr` app manifest",
                )
            if rel in {"src/gui.rs", "tests/gui_e2e.rs"}:
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({"gui"}),
                    reason="GUI entrypoint/e2e",
                )
            single_desktop_tests = {
                "tests/hyprland_e2e.rs": "hyprland",
                "tests/sway_e2e.rs": "sway",
                "tests/niri_e2e.rs": "niri",
                "tests/kwin_e2e.rs": "kwin",
                "tests/mutter_e2e.rs": "mutter",
                "tests/x11_e2e.rs": "x11",
                "tests/xorg_e2e.rs": "xorg",
            }
            if rel in single_desktop_tests:
                desktop = single_desktop_tests[rel]
                return FileDecision(
                    path=path,
                    jobs=jobs,
                    e2e=frozenset({desktop}),
                    reason=f"`dsplr` {desktop} e2e test",
                )
            return FileDecision(
                path=path,
                jobs=jobs,
                e2e=ALL_E2E,
                reason="shared `dsplr` CLI code",
            )

        return FileDecision(
            path=path,
            jobs=ALL_NON_E2E_JOBS,
            e2e=ALL_E2E,
            reason=f"unrecognized app `{app}` (fail-safe)",
        )

    # 7. E2E harnesses and support modules (`tests/e2e/...`).
    if path.startswith("tests/e2e/"):
        rel = path[len("tests/e2e/") :]
        harness_map: dict[str, frozenset[str]] = {
            "headless-hyprland.sh": frozenset({"hyprland"}),
            "headless-sway.sh": frozenset({"sway", "gui"}),
            "headless-niri.sh": frozenset({"niri"}),
            "headless-kwin.sh": frozenset({"kwin"}),
            "headless-mutter.sh": frozenset({"mutter"}),
            "headless-x11.sh": frozenset({"x11", "xorg"}),
            "x-guard.sh": ALL_E2E,
        }
        if rel in harness_map:
            return FileDecision(
                path=path,
                jobs=frozenset(),
                e2e=harness_map[rel],
                reason="e2e shell harness",
            )

        support_map: dict[str, frozenset[str]] = {
            "hyprland_support.rs": frozenset({"hyprland"}),
            "sway_support.rs": frozenset({"sway", "gui"}),
            "niri_support.rs": frozenset({"niri"}),
            "kwin_support.rs": frozenset({"kwin"}),
            "mutter_support.rs": frozenset({"mutter"}),
            "x11_support.rs": frozenset({"x11", "xorg"}),
            "support.rs": ALL_E2E,
        }
        if rel in support_map:
            return FileDecision(
                path=path,
                jobs=RUST_CORE_JOBS,
                e2e=support_map[rel],
                reason="e2e Rust support module",
            )

        if rel.startswith("vm/"):
            if rel.endswith(".rs"):
                return FileDecision(
                    path=path,
                    jobs=RUST_CORE_JOBS,
                    e2e=ALL_E2E,
                    reason="e2e VM Rust file",
                )
            return FileDecision(
                path=path,
                jobs=frozenset(),
                e2e=ALL_E2E,
                reason="e2e VM script/asset",
            )

        if rel.endswith(".rs"):
            return FileDecision(
                path=path,
                jobs=RUST_CORE_JOBS,
                e2e=ALL_E2E,
                reason="shared e2e Rust file",
            )

        if rel.endswith(".sh"):
            return FileDecision(
                path=path,
                jobs=frozenset(),
                e2e=ALL_E2E,
                reason="shared e2e shell script",
            )

        return FileDecision(
            path=path,
            jobs=ALL_NON_E2E_JOBS,
            e2e=ALL_E2E,
            reason="unrecognized e2e file (fail-safe)",
        )

    # 8. Fail-safe default for any unrecognized path.
    return FileDecision(
        path=path,
        jobs=ALL_NON_E2E_JOBS,
        e2e=ALL_E2E,
        reason="unrecognized path (fail-safe)",
    )


def make_full_scope(reason: str, changed_files: Iterable[str] = ()) -> ScopeResult:
    files = tuple(sorted({normalize_path(p) for p in changed_files if p}))
    jobs = {job: True for job in ALL_JOBS}
    job_triggers = {job: () for job in ALL_JOBS}
    e2e_triggers = {desktop: () for desktop in ALL_E2E_DESKTOPS}
    return ScopeResult(
        full_run=True,
        full_run_reason=reason,
        changed_files=files,
        jobs=jobs,
        e2e_desktops=ALL_E2E_DESKTOPS,
        job_triggers=job_triggers,
        e2e_triggers=e2e_triggers,
        decisions=(),
    )


def compute_scope(
    event_name: str,
    changed_files: Iterable[str] | None,
) -> ScopeResult:
    """Compute job and e2e selections for a CI run."""
    if event_name != "pull_request":
        return make_full_scope(
            reason=f"full run on `{event_name}` event (scoping applies only to `pull_request`)"
        )

    if changed_files is None:
        return make_full_scope(
            reason="could not determine changed files (fail-safe: running full suite)"
        )

    files = tuple(sorted({normalize_path(p) for p in changed_files if p}))
    if not files:
        return make_full_scope(
            reason="empty diff relative to PR base (fail-safe: running full suite)"
        )

    decisions = tuple(classify_file(path) for path in files)
    job_trigger_lists: dict[str, list[str]] = {job: [] for job in ALL_JOBS}
    e2e_trigger_lists: dict[str, list[str]] = {
        desktop: [] for desktop in ALL_E2E_DESKTOPS
    }

    for decision in decisions:
        for job in decision.jobs:
            job_trigger_lists[job].append(decision.path)
        for desktop in decision.e2e:
            e2e_trigger_lists[desktop].append(decision.path)
        if decision.e2e:
            job_trigger_lists["e2e"].append(decision.path)

    selected_desktops = tuple(
        desktop for desktop in ALL_E2E_DESKTOPS if e2e_trigger_lists[desktop]
    )
    jobs = {job: bool(job_trigger_lists[job]) for job in ALL_JOBS}

    return ScopeResult(
        full_run=False,
        full_run_reason=None,
        changed_files=files,
        jobs=jobs,
        e2e_desktops=selected_desktops,
        job_triggers={job: tuple(paths) for job, paths in job_trigger_lists.items()},
        e2e_triggers={
            desktop: tuple(paths) for desktop, paths in e2e_trigger_lists.items()
        },
        decisions=decisions,
    )


def format_file_list(paths: tuple[str, ...], limit: int = 5) -> str:
    if not paths:
        return ""
    shown = [f"`{p}`" for p in paths[:limit]]
    extra = len(paths) - limit
    if extra > 0:
        shown.append(f"(+{extra} more)")
    return ", ".join(shown)


def render_scope_summary(result: ScopeResult) -> str:
    """Render a markdown summary for $GITHUB_STEP_SUMMARY."""
    lines: list[str] = ["## CI Scope", ""]
    if result.full_run:
        lines.append(f"**Mode:** Full run — {result.full_run_reason}")
        lines.append("")
    else:
        n_files = len(result.changed_files)
        noun = "file" if n_files == 1 else "files"
        lines.append(f"**Mode:** Scoped pull request ({n_files} changed {noun})")
        lines.append("")

    all_skipped = (
        not result.full_run
        and all(not enabled for enabled in result.jobs.values())
    )
    if all_skipped:
        aur_count = sum(
            1 for decision in result.decisions if decision.path.startswith("pkg/aur/")
        )
        if result.decisions and aur_count == len(result.decisions):
            all_skipped_prefix = "only AUR packaging metadata changed"
        elif aur_count == 0:
            all_skipped_prefix = "only docs/repo-meta files changed"
        else:
            all_skipped_prefix = "only docs/repo-meta/packaging files changed"
        all_skipped_reason = (
            f"{all_skipped_prefix} ({format_file_list(result.changed_files)})"
        )
    else:
        all_skipped_reason = ""

    lines.append("### Jobs")
    lines.append("")
    lines.append("| Job | Action | Reason |")
    lines.append("| --- | --- | --- |")
    for job in ALL_JOBS:
        if result.jobs[job]:
            if result.full_run:
                reason = result.full_run_reason or "full run"
            elif job == "e2e":
                desktops = ", ".join(f"`{d}`" for d in result.e2e_desktops)
                reason = f"selected desktops: {desktops} ({format_file_list(result.job_triggers[job])})"
            else:
                reason = f"triggered by {format_file_list(result.job_triggers[job])}"
            lines.append(f"| `{job}` | Run | {reason} |")
        else:
            if all_skipped:
                reason = all_skipped_reason
            else:
                reason = (
                    f"{SKIP_REASON_HINTS[job]} "
                    f"(changed: {format_file_list(result.changed_files)})"
                )
            lines.append(f"| `{job}` | Skip | {reason} |")

    lines.append("")
    lines.append("### E2E Desktops")
    lines.append("")
    lines.append("| Desktop | Action | Reason |")
    lines.append("| --- | --- | --- |")
    for desktop in ALL_E2E_DESKTOPS:
        if desktop in result.e2e_desktops:
            if result.full_run:
                reason = result.full_run_reason or "full run"
            else:
                reason = f"triggered by {format_file_list(result.e2e_triggers[desktop])}"
            lines.append(f"| `{desktop}` | Run | {reason} |")
        else:
            if all_skipped:
                reason = all_skipped_reason
            else:
                reason = (
                    "not affected by changed files "
                    f"({format_file_list(result.changed_files)})"
                )
            lines.append(f"| `{desktop}` | Skip | {reason} |")

    if result.decisions:
        lines.append("")
        if len(result.decisions) > 20:
            lines.append(
                f"<details><summary>Changed files ({len(result.decisions)})</summary>"
            )
            lines.append("")
            for decision in result.decisions:
                lines.append(f"- `{decision.path}` — {decision.reason}")
            lines.append("")
            lines.append("</details>")
        else:
            lines.append("### Changed Files")
            lines.append("")
            for decision in result.decisions:
                lines.append(f"- `{decision.path}` — {decision.reason}")

    lines.append("")
    return "\n".join(lines)


def git_changed_files(base_sha: str, head_sha: str) -> tuple[list[str] | None, str | None]:
    """Return changed files between base_sha and head_sha, or (None, error_reason)."""
    if not base_sha or not head_sha:
        return None, "missing PR base/head SHA (fail-safe: running full suite)"

    cmd = [
        "git",
        "diff",
        "--name-only",
        "--no-renames",
        "-z",
        f"{base_sha}...{head_sha}",
    ]
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            errors="surrogateescape",
            check=False,
        )
    except (OSError, UnicodeDecodeError) as exc:
        print(f"scope-pr: git diff failed: {exc}", file=sys.stderr)
        return (
            None,
            f"`git diff` failed ({exc}; fail-safe: running full suite)",
        )
    if proc.returncode != 0:
        err = proc.stderr.strip() or f"exit status {proc.returncode}"
        print(f"scope-pr: git diff failed: {err}", file=sys.stderr)
        return (
            None,
            f"`git diff` failed ({err}; fail-safe: running full suite)",
        )

    files = [entry for entry in proc.stdout.split("\0") if entry]
    return files, None


def evaluate_gate(needs: dict[str, Any]) -> tuple[bool, str]:
    """Verify the `ci` summary gate against GitHub Actions `needs` context."""
    changes = needs.get("changes")
    changes_result = (
        changes.get("result") if isinstance(changes, dict) else "missing"
    )
    changes_outputs = (
        changes.get("outputs")
        if isinstance(changes, dict) and isinstance(changes.get("outputs"), dict)
        else {}
    )

    ok = changes_result == "success"
    rows: list[tuple[str, str, str, str]] = [
        (
            "changes",
            "true",
            str(changes_result),
            "OK" if changes_result == "success" else "FAIL (`changes` did not succeed)",
        )
    ]

    # Parse selected desktops for display when e2e ran.
    selected_desktops: list[str] = []
    raw_matrix = changes_outputs.get("e2e_matrix")
    if isinstance(raw_matrix, str) and raw_matrix:
        try:
            parsed = json.loads(raw_matrix)
            if isinstance(parsed, list):
                selected_desktops = [
                    str(item["desktop"])
                    for item in parsed
                    if isinstance(item, dict) and "desktop" in item
                ]
        except json.JSONDecodeError:
            selected_desktops = []

    for job in ALL_JOBS:
        expected = changes_outputs.get(JOB_OUTPUT_KEYS[job])
        job_info = needs.get(job)
        result = (
            job_info.get("result") if isinstance(job_info, dict) else "missing"
        )
        label = job
        if job == "e2e" and selected_desktops:
            label = f"e2e ({', '.join(selected_desktops)})"

        if changes_result != "success":
            verdict = "FAIL (`changes` did not succeed)"
            ok = False
        elif expected == "true":
            if result == "success":
                verdict = "OK"
            elif result == "skipped":
                verdict = "FAIL (skipped when scheduled to run)"
                ok = False
            else:
                verdict = f"FAIL ({result})"
                ok = False
        elif expected == "false":
            if result == "skipped":
                verdict = "OK (intentionally skipped)"
            elif result == "success":
                verdict = "OK"
            else:
                verdict = f"FAIL ({result})"
                ok = False
        else:
            verdict = f"FAIL (invalid `changes` output: {expected!r})"
            ok = False

        rows.append(
            (
                label,
                str(expected) if expected is not None else "missing",
                str(result),
                verdict,
            )
        )

    lines = [
        "## CI Summary",
        "",
        f"**Overall:** {'PASS' if ok else 'FAIL'}",
        "",
        "| Job | Scheduled | Result | Verdict |",
        "| --- | --- | --- | --- |",
    ]
    for label, expected_str, result_str, verdict in rows:
        lines.append(f"| `{label}` | `{expected_str}` | `{result_str}` | {verdict} |")
    lines.append("")
    return ok, "\n".join(lines)


def append_summary(markdown: str) -> None:
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as fh:
            fh.write(markdown)
            if not markdown.endswith("\n"):
                fh.write("\n")


def write_github_outputs(outputs: dict[str, str]) -> None:
    output_path = os.environ.get("GITHUB_OUTPUT")
    if output_path:
        with open(output_path, "a", encoding="utf-8") as fh:
            for key, value in outputs.items():
                if "\n" in value or "\r" in value:
                    raise ValueError(f"output {key!r} contains newline")
                fh.write(f"{key}={value}\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--gate",
        action="store_true",
        help="verify the final `ci` summary gate using NEEDS_JSON",
    )
    parser.add_argument(
        "--event",
        default=os.environ.get("EVENT_NAME", ""),
        help="GitHub event name (defaults to $EVENT_NAME)",
    )
    parser.add_argument(
        "--base",
        default=os.environ.get("BASE_SHA", ""),
        help="PR base commit SHA (defaults to $BASE_SHA)",
    )
    parser.add_argument(
        "--head",
        default=os.environ.get("HEAD_SHA", ""),
        help="PR head commit SHA (defaults to $HEAD_SHA)",
    )
    parser.add_argument(
        "--files",
        nargs="*",
        default=None,
        help="explicit list of changed files (skips git diff; useful for testing)",
    )
    parser.add_argument(
        "--needs-json",
        default=None,
        help="explicit JSON string for --gate (defaults to $NEEDS_JSON)",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="print computed outputs as JSON to stdout",
    )
    args = parser.parse_args(argv)

    if args.gate:
        raw = (
            args.needs_json
            if args.needs_json is not None
            else os.environ.get("NEEDS_JSON", "")
        )
        try:
            needs = json.loads(raw) if raw else {}
        except json.JSONDecodeError as exc:
            summary = f"## CI Summary\n\n**Overall:** FAIL — invalid NEEDS_JSON: {exc}\n"
            append_summary(summary)
            print(summary, file=sys.stderr)
            return 1
        if not isinstance(needs, dict):
            summary = "## CI Summary\n\n**Overall:** FAIL — NEEDS_JSON is not an object\n"
            append_summary(summary)
            print(summary, file=sys.stderr)
            return 1

        ok, summary = evaluate_gate(needs)
        append_summary(summary)
        print(summary)
        return 0 if ok else 1

    if args.event != "pull_request":
        result = compute_scope(args.event or "unknown", None)
    elif args.files is not None:
        result = compute_scope("pull_request", args.files)
    else:
        files, err_reason = git_changed_files(args.base, args.head)
        if err_reason is not None:
            result = make_full_scope(reason=err_reason)
        else:
            result = compute_scope("pull_request", files)

    outputs = result.github_outputs()
    write_github_outputs(outputs)
    summary = render_scope_summary(result)
    append_summary(summary)

    if args.json:
        print(json.dumps(outputs, indent=2))
    else:
        print(summary)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
