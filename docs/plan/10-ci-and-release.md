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
| `ci`         | required-check summary gate (`name: CI`, `if: always()`) over `changes` and all jobs           |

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
- **Package metadata** (`README.md`, `LICENSE`): trigger `package` only
  (`README.md` is bundled into `.crate` archives via `readme.workspace = true`;
  `LICENSE` is copied into release tarballs in `build` and triggers `package`
  conservatively).
- **Docs, repo metadata, and AUR templates only** (`docs/**`, `CHANGELOG.md`,
  `pkg/aur/**`, editor/git dotfiles, `.github`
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
job (`name: CI`, `if: always()`) depends on `changes` and every downstream job,
writes a summary table, and passes only when `changes` succeeded and every
downstream job either succeeded or was skipped because `changes` set its output
to `false` — so branch protection and the Phase 2 release jobs only need to
require `CI`, while an unexpected skip, failure, or cancellation fails the gate.
`.github/scripts/test-scope-pr.py` (stdlib-only, run by `changes` on every CI
run) unit-tests the mapping, matrix JSON, git rename handling, gate checks,
`ci.yml` job wiring (including release jobs), and that `publish-crates`'s
`ORDER` matches every publishable workspace crate in topological order.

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

Implemented in `.github/workflows/ci.yml` following `lyr`'s pipeline, Linux-only
with `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` targets pinned
to glibc `2.28` via `cargo-zigbuild`:

| Job                      | When                                                                       | What                                                                                                                                                                                                                                                                                                                                 |
| ------------------------ | -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `build`                  | non-PR (`needs: [test, smoke]`)                                            | checks tag matches workspace `Cargo.toml` on `v*` tags, builds both Linux targets via `cargo zigbuild` (`glibc 2.28`), smokes `x86_64`, bundles `dsplr`, `README.md`, `LICENSE`, `dsplr.1`, and `completions/{dsplr.bash,_dsplr,dsplr.fish,dsplr.nu}` from `dsplr-docs` into `.tar.gz` + `.sha256`, uploads `dsplr-release-<target>` |
| `smoke-cross`            | non-PR (`needs: [build]`, `ubuntu-24.04-arm`)                              | downloads `dsplr-release-aarch64-unknown-linux-gnu`, verifies `.sha256`, unpacks, runs `./unpacked/dsplr --version`, checks `dsplr.1` and all completions are non-empty                                                                                                                                                              |
| `publish-github-release` | `v*` tag (`push` / `workflow_dispatch`), `needs: [ci, build, smoke-cross]` | downloads `dsplr-release-*` and publishes the GitHub Release via `softprops/action-gh-release@v3` with generated release notes (`prerelease` if tag contains `-`)                                                                                                                                                                    |
| `publish-crates`         | after `publish-github-release`                                             | idempotent topological publish of `dsplr-model dsplr-config dsplr-persist dsplr-core dsplr-backend dsplr-gui dsplr` with `cargo metadata` drift guard, sparse index polling, CDN lag retries, and RFC 1123 `429` retry parsing                                                                                                       |
| `aur-bin`                | after `publish-github-release` (`archlinux`)                               | fetches release `.sha256` files, renders `pkg/aur/PKGBUILD-bin.in`, runs `makepkg --printsrcinfo`, pushes `dsplr-bin` to AUR with pinned host keys and inline `GIT_SSH_COMMAND`                                                                                                                                                      |
| `tag-release-status`     | `always()` on `v*` tag `push`                                              | requires `all(. == "success")` across `ci`, `build`, `smoke-cross`, `publish-github-release`, `publish-crates`, and `aur-bin`                                                                                                                                                                                                        |

### Remaining external setup (outside this repo)

- Add repository secret `CARGO_REGISTRY_TOKEN` for `publish-crates`.
- Add repository secret `AUR_SSH_KEY` (and register the `dsplr-bin` AUR package)
  for `aur-bin`.
- Add the `dsplr` project entry to `kryptic.sh`.
