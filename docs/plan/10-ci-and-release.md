# 10 — CI and release

## Template

lyr's pipeline (itself from tmxr and hrdr) is the template: PR/main checks plus
tag-triggered release jobs. dsplr is Linux-only, so the matrix is ubuntu only
(with `ubuntu-24.04-arm` for the `aarch64` release smoke).

## Phase 1 — scaffold (M0)

`.github/workflows/ci.yml` on `pull_request`, `push` to `main`, `v*` tags and
`workflow_dispatch`:

| Job          | What                                                                                           |
| ------------ | ---------------------------------------------------------------------------------------------- |
| `changes`    | scopes `pull_request` runs from the diff via `.github/scripts/scope-pr.py`                     |
| `fmt`        | `cargo fmt --all --check`                                                                      |
| `clippy`     | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`                |
| `test`       | `cargo nextest run --workspace --all-features --locked --no-fail-fast` + doctests              |
| `smoke`      | build, `dsplr --version`, `dsplr --help`, completions + man page (`dsplr-docs` on non-PR runs) |
| `package`    | `cargo package --workspace --locked`                                                           |
| `leak-guard` | the suite with `$HOME` and XDG dirs at an empty sentinel; fails if a test writes there         |
| `machete`    | unused dependencies                                                                            |
| `deny`       | `cargo deny --all-features check`                                                              |
| `audit`      | `cargo audit`                                                                                  |
| `ci`         | required-check verdict (`name: CI`, `if: always()`) over `changes` and all jobs                |

### PR path-scoping and verdict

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
- **Package metadata** (`README.md`, `LICENSE`): trigger `package` only
  (`README.md` is bundled into `.crate` archives via `readme.workspace = true`;
  `LICENSE` is copied into release tarballs in `build` and triggers `package`
  conservatively).
- **Docs, repo metadata, and AUR repository files only** (`docs/**`,
  `CHANGELOG.md`, `pkg/aur/**`, editor/git dotfiles, `.github`
  templates/CODEOWNERS/dependabot/cron): skip all Rust and `e2e` jobs.
- **Tool configs:** `rustfmt.toml` -> `fmt`; `clippy.toml` -> `clippy`;
  `deny.toml` -> `deny`; `.config/nextest.toml` -> `test` and `leak-guard`.
- **Workspace crates and apps:** crate `Cargo.toml` files trigger all Rust
  checks including `deny`, `audit`, and `package`; Rust/data files under
  `crates/**` and `apps/**` trigger `fmt`, `clippy`, `machete`, `test`,
  `leak-guard`, `smoke`, and `package` (not `deny`/`audit`). Each path selects
  only the `e2e` desktops that depend on it (shared crates select every `e2e`
  desktop; per-desktop backends, persistence modules, GUI code, and
  single-desktop tests select their matching subset;
  `crates/dsplr-backend/tests/fixtures/**` runs unit tests and packaging without
  `e2e`).
- **E2E harnesses** (`tests/e2e/**`): shell harnesses and VM scripts trigger
  only their matching `e2e` entries; Rust support modules (`*_support.rs`,
  `support.rs`) also trigger `fmt`, `clippy`, `machete`, `test` and
  `leak-guard`.

`changes` writes a run-summary table to `$GITHUB_STEP_SUMMARY` showing which
jobs and `e2e` desktops run and why each skipped one was skipped. The final `ci`
job (`name: CI`, `if: always()`) depends on `changes` and every downstream job.
Its first step fails when its `needs` and the `changes` job's outputs name
different jobs or an output is neither `true` nor `false`, since a job missing
from either would be skipped on every event. It then hands `needs` to the shared
`ci-verdict` action with `allow-skipped: '*'` and `require-success: changes`:
`changes` and every job that ran must succeed, and a job `changes` did not
choose may be skipped. So branch protection only needs to require `CI`, while a
failure or cancellation fails it. `.github/scripts/test-scope-pr.py`
(stdlib-only, run by `changes` on every CI run) unit-tests the mapping, matrix
JSON, git rename handling and `ci.yml` job wiring (including the release jobs).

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

Conventions as lyr: `RUSTFLAGS=-D warnings`, a concurrency group that cancels
only a superseded pull request run (every push is its own group),
`fail-fast: false`, `Swatinem/rust-cache`, `taiki-e/install-action` for nextest,
the shared `rust-setup` (which follows `rust-toolchain.toml` and caches cargo)
in the Rust jobs, the shared `machete`, `cargo-deny` and `cargo-audit` actions,
`cron.yml` for a weekly `cargo deny`, `dependabot.yml`, `CODEOWNERS`, PR and
issue templates, `.config/nextest.toml`.

## Phase 2 — release (M9)

Implemented in `.github/workflows/ci.yml` following `tmxr`'s and `gpur`'s
pipeline, Linux-only with `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu` targets pinned to glibc `2.28` via `cargo-zigbuild`.
The release steps are the shared actions of `kryptic-sh/actions`, pinned by
commit. The build legs only upload workflow artifacts; one `github-release` job
creates the release with every archive once every check and every leg has
passed. A run that fails in `github-release` or before it leaves no release
behind; later failures leave it up, and "Re-run failed jobs" resumes the rest.
Release jobs run on a `v*` ref only, so a `workflow_dispatch` from a branch
publishes nothing, and the jobs that read secrets run in the `release`
environment (a `v*` tag policy).

| Job                  | When                                                   | What                                                                                                                                                                                                                                                                                                                                               |
| -------------------- | ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `preflight`          | non-PR                                                 | on a `v*` tag, checks the tag matches the `dsplr` crate's version, read through `cargo metadata`, and dry-runs `github-release` (the changelog must have the tag's section); a no-op elsewhere                                                                                                                                                     |
| `build`              | non-PR (`needs: [preflight, test, smoke]`)             | builds both Linux targets via `cargo zigbuild` (`glibc 2.28`), smokes `x86_64`, bundles `dsplr`, `README.md`, `LICENSE`, `dsplr.1`, and `completions/{dsplr.bash,_dsplr,dsplr.fish,dsplr.nu}` from `dsplr-docs` into `.tar.gz` + `.sha256`, uploads `dsplr-release-<target>`                                                                       |
| `smoke-cross`        | non-PR (`needs: [build]`, `ubuntu-24.04-arm`)          | downloads `dsplr-release-aarch64-unknown-linux-gnu`, verifies `.sha256`, unpacks, runs `./unpacked/dsplr --version`, checks `dsplr.1` and all completions are non-empty                                                                                                                                                                            |
| `github-release`     | `v*` tag, after every check, `build` and `smoke-cross` | downloads `dsplr-release-*` and creates the release with `kryptic-sh/actions/github-release`: notes from the changelog's section for the tag, every archive and checksum attached, `prerelease` if the tag contains `-`, never overwriting an asset                                                                                                |
| `publish-crates`     | `v*` tag, after the above and `github-release`         | `kryptic-sh/actions/crates-publish` publishes every publishable workspace crate in dependency order (idempotent, rate-limit and index waits), then a step confirms `dsplr` is on crates.io; `environment: release`                                                                                                                                 |
| `aur-bin`            | `v*` tag, not a prerelease, after `publish-crates`     | `kryptic-sh/actions/aur-bin` renders the PKGBUILD from the `dsplr` crate's `Cargo.toml` (its `[package.metadata.kryptic]` table for the depends, completions and man page), writes `.SRCINFO` in an Arch container and pushes `dsplr-bin` to the AUR, with the 0BSD `LICENSE` it writes and `pkg/aur/.gitignore` beside it; `environment: release` |
| `rehearse-release`   | push to `main`                                         | dry-runs `github-release` (only once the changelog has the section or a `v*` tag exists), `crates-publish` and, once the release exists, `aur-bin`, so a missing changelog section, an unpackageable crate or a broken PKGBUILD shows before a tag is cut                                                                                          |
| `tag-release-status` | `always()` on `v*` tag `push`                          | `ci-verdict` over `ci`, `preflight`, `build`, `smoke-cross`, `github-release`, `publish-crates` and `aur-bin`; only `aur-bin` may be skipped (a prerelease)                                                                                                                                                                                        |

### Remaining external setup (outside this repo)

- Set `CARGO_REGISTRY_TOKEN` and `AUR_SSH_KEY` in the repository's `release`
  environment (`gh secret set <NAME> --env release -R kryptic-sh/dsplr`); the
  jobs fall back to a repository or organisation secret of the same name until
  then.
- Register the `dsplr-bin` AUR package for `aur-bin`.
- Add the `dsplr` project entry to `kryptic.sh`.
