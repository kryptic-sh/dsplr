# 10 — CI and release

## Template

lyr's pipeline (itself from tmxr and hrdr) is the template: checks now, release
jobs at the first release. dsplr is Linux-only, so the matrix is ubuntu only.

## Phase 1 — scaffold (M0)

`.github/workflows/ci.yml` on `pull_request`, `push` to `main`, `v*` tags and
`workflow_dispatch`:

| Job          | What                                                                                   |
| ------------ | -------------------------------------------------------------------------------------- |
| `changes`    | scopes `pull_request` runs from the diff via `.github/scripts/scope-pr.py`             |
| `fmt`        | `cargo fmt --all --check`                                                              |
| `clippy`     | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`        |
| `test`       | `cargo nextest run --workspace --all-features --locked --no-fail-fast` + doctests      |
| `smoke`      | build, `dsplr --version`, `dsplr --help`                                               |
| `leak-guard` | the suite with `$HOME` and XDG dirs at an empty sentinel; fails if a test writes there |
| `machete`    | unused dependencies                                                                    |
| `deny`       | `cargo deny --all-features check`                                                      |
| `audit`      | `cargo audit`                                                                          |
| `ci`         | required-check summary gate (`name: CI`, `if: always()`) over `changes` and all jobs   |

### PR path-scoping and summary gate

Every run starts in `changes`, which runs the scope unit tests
(`.github/scripts/test-scope-pr.py`) and invokes `.github/scripts/scope-pr.py`
(stdlib-only Python 3, no third-party path-filter action). On `push` to `main`,
`v*` tags and `workflow_dispatch`, it selects every job and every `e2e` matrix
entry unconditionally without diffing. On `pull_request`, it checks out with
full history (`fetch-depth: 0`), lists the changed paths with
`git diff --name-only --no-renames -z "$BASE_SHA...$HEAD_SHA"`, and emits
boolean job outputs plus the filtered `e2e_matrix` JSON array:

- **Fail-safe:** `.github/workflows/ci.yml`, `.github/scripts/**`, root
  `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, an empty or failed diff,
  and any unrecognized path select every job and every `e2e` matrix entry.
- **Docs and repo metadata only** (`docs/**`, `README.md`, `CHANGELOG.md`,
  `LICENSE`, editor/git dotfiles, `.github`
  templates/CODEOWNERS/dependabot/cron): skip all Rust and `e2e` jobs.
- **Tool configs:** `rustfmt.toml` -> `fmt`; `clippy.toml` -> `clippy`;
  `deny.toml` -> `deny`; `.config/nextest.toml` -> `test` and `leak-guard`.
- **Workspace crates and apps:** crate `Cargo.toml` files trigger all Rust
  checks including `deny` and `audit`; Rust/data files under `crates/**` and
  `apps/**` trigger `fmt`, `clippy`, `machete`, `test`, `leak-guard` and `smoke`
  (not `deny`/`audit`). Each path selects only the `e2e` desktops that depend on
  it (shared crates select every `e2e` desktop; per-desktop backends,
  persistence modules, GUI code, and single-desktop tests select their matching
  subset; `crates/dsplr-backend/tests/fixtures/**` runs unit tests without
  `e2e`).
- **E2E harnesses** (`tests/e2e/**`): shell harnesses and VM scripts trigger
  only their matching `e2e` entries; Rust support modules (`*_support.rs`,
  `support.rs`) also trigger `fmt`, `clippy`, `machete`, `test` and
  `leak-guard`.

`changes` writes a run-summary table to `$GITHUB_STEP_SUMMARY` showing which
jobs and `e2e` desktops run and why each skipped one was skipped. The final `ci`
job (`name: CI`, `if: always()`) depends on `changes` and every downstream job,
writes a summary table, and passes only when `changes` succeeded and every
downstream job either succeeded or was skipped because `changes` set its output
to `false` — so branch protection and future release jobs only need to require
`CI`, while an unexpected skip, failure, or cancellation fails the gate.
`.github/scripts/test-scope-pr.py` (stdlib-only, run by `changes` on every CI
run) unit-tests the mapping, matrix JSON, git rename handling, gate checks, and
`ci.yml` wiring.

`e2e` is a matrix with one entry per desktop, each running that desktop's
`tests/e2e/headless-<desktop>.sh` harness and `<desktop>_e2e` test inside a KVM
VM (an Arch cloud image with a virtio GPU): a runner has no GPU render node, and
Hyprland cannot allocate buffers without one. Hyprland, sway and niri (nested in
a headless sway), KWin (its virtual backend) and Mutter (headless, on a D-Bus
session bus of the harness's own) are in it now, and a `gui` entry runs the
GUI's test (`gui_e2e`, which names its own test and harness, `sway`, and runs
with `VK_DRIVER_FILES` set for lavapipe); X11 (M7) joins with its backend. The
VM's setup retries its package install with a growing wait, and a step that
leaves nothing to test with (the install, `seatd`, the test user) ends the run
with its own status (`pacman failed`) and a `reason` holding its log's tail,
which the CI step prints. The `test` job also starts private `dbus-daemon`s for
the GNOME backend's unit tests, so the runner needs `dbus-daemon` (Ubuntu's
images have it; not checked in a run yet). Test compositors never run on or
against a desktop session: private runtime directory, no shared sockets, no
seat.

Conventions as lyr: `RUSTFLAGS=-D warnings`, a concurrency group cancelling
superseded non-tag runs, `fail-fast: false`, `Swatinem/rust-cache`,
`taiki-e/install-action` for nextest, machete, deny and audit, `cron.yml` for a
weekly `cargo deny`, `dependabot.yml`, `CODEOWNERS`, PR and issue templates,
`.config/nextest.toml`.

## Phase 2 — release (M9)

Tag-triggered: Linux x86_64 and aarch64 binaries, an AUR package (`pkg/`, as lyr
and pikr), crates.io publish of the workspace in dependency order, completions
and man page in the archive, a site entry on kryptic.sh. Each publish job gated
on the build jobs; the release is checked by enumerating the run's jobs and
confirming the artifacts landed.
