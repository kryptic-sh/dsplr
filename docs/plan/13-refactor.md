# Refactor: file seams, long functions, names and idiom

## Status

Planned. Written on 2026-12-23 against `7db026a`, at the owner's request for a
refactor plan covering all the code. Nothing here is done. No slice starts
before the owner has reviewed this plan and says so.

This is a work plan, not a design doc. It brings the code in line with the
organisation rules in `AGENTS.md`.

## Survey

No file is past a limit: none has more than 1,500 production lines or 3,000 test
lines. The Rust files hold about 29,400 production lines and 28,300 test lines.
Production lines are those outside inline test modules. `tests.rs` files and
`tests/` directories count as test. Watch for test strings with a `}` in the
first column: a count by braces ends the test module there and reads
`sway/save.rs` and the sway and niri `write.rs` as far bigger than they are.

Files to split. Sizes are production / test lines. `mod` is the file that keeps
the module's name and everything not listed for a new file.

| File (under `crates/dsplr-*/src` or `apps/dsplr/src`) | Size        | New modules and what goes in them            |
| ----------------------------------------------------- | ----------- | -------------------------------------------- |
| `backend` `randr/plan.rs`                             | 1,136 / 73  | `plan/{mod, rotation, modes, crtcs}.rs`      |
| `gui` `window.rs`                                     | 1,077 / 950 | `window/{mod, link, input, frame, tests}.rs` |
| `backend` `kde/connection.rs`                         | 992 / 256   | `connection/{mod, events, custom_modes}.rs`  |
| `backend` `randr/x11.rs`                              | 833 / 176   | `x11/{mod, worker, read, send, tests}.rs`    |
| `backend` `lib.rs`                                    | 733 / 74    | keep `lib.rs`; add `error.rs`, `persist.rs`  |
| app `profile.rs`                                      | 632 / 92    | `profile/{mod, import}.rs`                   |
| app `gui.rs`                                          | 606 / 89    | `gui/{mod, follow, requests}.rs`             |
| `persist` `kanshi/config.rs`                          | 580 / 232   | add `kanshi/include.rs`                      |
| `persist` `hyprland/save.rs`                          | 533 / 944   | add `hyprland/main_config.rs`                |
| app `apply.rs`                                        | 498 / 335   | `apply/{mod, guard, bind}.rs`                |
| app `watch.rs`                                        | 486 / 228   | add `backoff.rs`                             |
| `core` `dialog.rs`                                    | 228 / 111   | add `identify.rs`, `screens.rs`              |
| `persist` `niri/mod.rs`                               | 207 / 135   | add `niri/tokens.rs`                         |

What goes where. A private constant or type used only by moved items moves with
them.

- `randr/plan`: `rotation` takes `rotation`, `equivalent_rotation`, `transform`,
  `can_use_rotation` and `geometry`. `modes` takes `choose_mode` and
  `create_mode`. `crtcs` takes `check_crtc_for_output` through
  `mark_changing_crtcs`. The panning functions stay in `mod`.
- `window`: `link` takes `Channels`, `Asked`, `receive`, `reply`, `answer`,
  `request` and `backend_stopped`. `input` takes `handle`, `button`, `key`,
  `act`, `quit`, `enter_panel`, `leave_panel` and `let_go`. `frame` takes
  `frame`, `build`, `follow_selection`, `apply` and `QUIT_PROMPT`; `input` also
  takes `PANEL_NOTICE`. `mod` keeps the loop, the dialogs and `command`.
- `kde/connection`: `events` takes `Kind`, `DeviceSlot`, `Kde` and its impls,
  `device_event`, `release_mode` and `MODE_RELEASE_SINCE`. `custom_modes` takes
  the custom-mode half of `Connection::apply`, `add_modes`, `lists_by_uuid`,
  `Added`, `chosen`, `new_mode` and `fill_mode_list`. `mod` keeps `Connection`.
- `randr/x11`: `worker` takes `SERVERS`, `server_lock`, `on_server`,
  `connect_and`, `blocking` and `blocking_for`. `read` takes `read`, `version`
  and `EDID_LONGS`. `send` takes `send`, `send_operations`, `status`,
  `crcbl_mode` and `crcbl_panning`. The Linux-only test module goes to
  `x11/tests.rs`, declared in `mod` under the same `cfg`.
- `backend` `lib.rs`: `error` takes `Error` and its predicates. `persist` takes
  `Persisted`, `Backend::persist`, `on_screen` and `native_persistence`.
- `profile/import`: `import_kanshi`, `import_autorandr`, `live` and
  `store_imported`.
- `gui`: `follow` takes `Following`, `Followed`, `next_followed` and `next_try`.
  `requests` takes `BackendThread`, `Window` and `ANSWER_GRACE`.
- `apply`: `guard` takes `Guard`, `Watchdog` and `prepare`, which own the revert
  process. `bind` takes `Unbound` and `bind`.
- `backoff`: `Backoff`, `BACKOFF_FIRST`, `BACKOFF_MAX`, `STAYED_UP` and
  `RECONNECT_TRIES`.
- `kanshi/include`: `expand` and `glob_matches`.
- `hyprland/main_config`: `MainConfig`, `find_config`, `main_rules`,
  `output_named`, `code`, `require_line`, `monitor_calls_after` and `MODULE`.
- `core`: `identify` takes `draw_identify` and the `IDENTIFY_*` constants.
  `screens` takes `Screen`, `match_screens` and `near`. `PAD`, `BORDER` and
  `TITLE_SIZE` draw both the dialog and the overlay: they stay in `dialog.rs`,
  as `pub(crate)` for `identify.rs`.
- `niri/tokens`: `Token`, `tokens` and `string`.

Left whole:

- `backend` `wlr/connection.rs` (535 / 81): one protocol connection. It has no
  custom-mode pass, which is what tips `kde/connection.rs` into three parts.
- App `main.rs` (647 / 622): the command line. Its clap types are declarations
  that only its own dispatch reads.
- `gui` `panel.rs` (519 / 203): the property panel's widgets. The stylesheet is
  a declarative list and the actions are a few widgets.
- `persist` `managed.rs` (441): the XDG helpers are a few short functions that
  only the savers call.
- `persist` `login.rs` (388): one job, saving on X11. It moves to `login/mod.rs`
  for the module style only.
- `persist` `sway/save.rs` (348) and `niri/save.rs` (340): one job each. They
  read the main config only to say what will override the save.
  `hyprland/save.rs` is split because it is over 500 lines and reads a Lua
  config besides the file it writes.

Scripts and workflows:

- `.github/scripts/scope-pr.py` (870 lines): one job, deciding and reporting
  what CI runs. Leave the file; cut `classify_file`.
- `.github/scripts/test-scope-pr.py` (1,014 test lines), `ci.yml` (773),
  `cron.yml` and the shell harnesses under `tests/e2e/` (at most 267 lines):
  nothing to split.
- The XML in `crates/dsplr-backend/protocols/` is vendored. The Lua fixture is
  test data. There is no JS, C, HTML, CSS or shader file.

What was read:

- In full (production part): the twelve files over 500 production lines, and
  `apply.rs`, `watch.rs`, `autorandr/mod.rs`, `autorandr/profiles.rs`,
  `flow.rs`, `hyprland/read.rs`, `wayland/client.rs`, `scope-pr.py`.
- Skimmed (module docs, item lists, searches, and the functions named below):
  every other Rust file, `ci.yml`, the shell harnesses and `test-scope-pr.py`.
- Not read: test code, apart from size, test names and what the moves depend on.

## Long functions

Cut these at their steps. Lengths are whole function lines.

| Function                          | Lines | Steps to take out                               |
| --------------------------------- | ----- | ----------------------------------------------- |
| `classify_file` (`scope-pr.py`)   | 381   | crate, app and e2e path rules                   |
| `read` (`randr/x11.rs`)           | 163   | resources, outputs, CRTCs                       |
| `event` (`Protocol for Kde`)      | 133   | one function per object kind                    |
| `state` (`kanshi/mod.rs`)         | 128   | resolving the mode                              |
| `draw_canvas` (`core/scene.rs`)   | 127   | on-canvas outputs, tray, problem outlines       |
| `config` (`kde/plan.rs`)          | 126   | mode request, KWin-only settings, mirror source |
| `state` (`autorandr/mod.rs`)      | 119   | refused settings, mode, placement               |
| `run_loop` (`gui` window)         | 116   | events, replies, identify, confirm, render      |
| `compare` (`model/compare.rs`)    | 109   | mirror and primary comparisons                  |
| `read_rules` (`hyprland/read.rs`) | 108   | one call into one rule                          |
| `persist` (`Backend`)             | 104   | one function per backend                        |
| `merged` (`hyprland/save.rs`)     | 96    | live entries and kept rules                     |
| `entry` (`randr/snapshot.rs`)     | 96    | identity from EDID, state from CRTC             |
| `expand` (`kanshi` include)       | 87    | variables, then globs                           |

Left alone, at 80 lines or more:

- `parse_workflow_jobs_stdlib` (142) and `assert_workflow_jobs_valid` (121) in
  `test-scope-pr.py`: test helpers, cut when next changed.
- `panel` (`core/panel.rs`, 132), `fields` (`gui/panel.rs`, 129): field lists,
  one entry for each field.
- `send_operations` (`randr/x11.rs`, 106): a flat match, one arm per
  `Operation`.
- `render_scope_summary` (`scope-pr.py`, 98): builds one report top to bottom.
- `capabilities` (`Backend`, 98): a declarative table per backend.
- `apply` (92) and `set_from` (86) in `randr/plan.rs`, `mode` (`randr/cvt.rs`,
  87): transcriptions of upstream functions (xrandr, libxcvt), kept one to one.
- `plan` (`gnome/plan.rs`, 92): its steps share most of their inputs.
- `entry` in `hyprland/read.rs` (96) and `hyprland/snapshot.rs` (87), `entry`
  (`wayland/heads.rs`, 82), `key` (window, 81): one mapping each.
- `watch::run` (89), `apply::drive` (87): one loop each; the steps are already
  functions.
- `event` (`wlr`, 86), `device_event` (`kde`, 84): one arm per protocol event.

Long test functions were not surveyed.

## Names

No config key, JSON key or `DSPLR_` variable changes. "Users" means someone who
runs `dsplr`. The crates are not released, so a library rename breaks nobody.

| Old                                     | New                                                        | Kind                 | Users see it |
| --------------------------------------- | ---------------------------------------------------------- | -------------------- | ------------ |
| `--confirm-timeout`                     | `--confirm-timeout-secs`                                   | flag (hidden)        | yes          |
| `restore --after`                       | `restore --after-secs`                                     | flag (hidden)        | yes          |
| `CONFIRM_TIMEOUT_SECS`                  | `DEFAULT_CONFIRM_TIMEOUT_SECS`                             | constant             | no           |
| `BACKOFF_FIRST`, `BACKOFF_MAX`          | `RECONNECT_FIRST_RETRY_DELAY`, `RECONNECT_MAX_RETRY_DELAY` | constant             | no           |
| `BUSY_RETRY`, `PRESENT_RETRY`           | `BUSY_RETRY_DELAY`, `PRESENT_RETRY_DELAY`                  | constant             | no           |
| `LOG_LIMIT`                             | `LOG_MAX_BYTES`                                            | constant             | no           |
| `MAX_REPLY`, `MAX_NAME_BYTES`           | `REPLY_MAX_BYTES`, `NAME_MAX_BYTES`                        | constant             | no           |
| `BLOCK` (`edid.rs`)                     | `BLOCK_BYTES`                                              | constant             | no           |
| `MESSAGE_HISTORY`                       | `MESSAGE_CAPACITY`                                         | constant             | no           |
| `detect::Named`                         | `BackendName`                                              | type                 | no           |
| `Named::from_name`                      | `impl FromStr for BackendName`                             | function             | no           |
| `keys::Named`                           | `NamedKey` (the `Key::Named` variant stays)                | type                 | no           |
| `autorandr::Read`                       | `ReadProfiles`                                             | type                 | no           |
| `Window` in `gui.rs`                    | `DialogConfirm`                                            | type                 | no           |
| `from`, `from_prefix` (autorandr)       | `profile_label`, `label_prefix`                            | function             | no           |
| `get_version` (`wlr/sway.rs`)           | `answers_get_version`                                      | function             | no           |
| `version` (`wlr/niri.rs`)               | `answers_version`                                          | function             | no           |
| `status` (`randr/x11.rs`)               | `check_status`                                             | function             | no           |
| `crcbl_mode`, `crcbl_panning`           | `to_crcbl_mode`, `to_crcbl_panning`                        | function             | no           |
| `live` (app `profile.rs`)               | `live_layout`                                              | function             | no           |
| `apply` (window), `vec`                 | `change_pending`, `to_vec2`                                | function             | no           |
| `Parser::expect` (`hyprland/lua.rs`)    | `Parser::require`                                          | function             | no           |
| `EVENT_NAME`, `BASE_SHA`, `HEAD_SHA`    | `DSPLR_` + the same                                        | environment variable | no (CI)      |
| `NEEDS`, `TAG`, `VERSION`, `REPOSITORY` | `DSPLR_` + the same                                        | environment variable | no (CI)      |
| `TEST`, `HARNESS`, `IMAGE`              | `DSPLR_E2E_TEST`, `DSPLR_E2E_HARNESS`, `DSPLR_VM_IMAGE`    | environment variable | no (CI)      |
| `the_identify_overlay`                  | `the_identify_overlay_names_its_output_and_description`    | test                 | no           |
| `the_owners_machine`                    | `the_owners_machine_draws_as_its_snapshot`                 | test                 | no           |
| `no_outputs`                            | `a_desktop_with_no_outputs_still_draws`                    | test                 | no           |
| `the_message_log`                       | `the_message_log_says_when_it_is_empty`                    | test                 | no           |

What the two visible renames ask of a user: a script passing the old flag
changes it. An old flag is not ignored: clap refuses it as unknown and exits 2.
Both get a `Breaking` entry in `CHANGELOG.md`, with no alias.

The autostart entry that `dsplr save` writes runs `restore --login --yes`
(`LOGIN_ARGS`). Those flags stay. Any later rename of them would break entries
already on disk.

No JSON key is renamed here. A later rename must raise `JSON_VERSION`:
`Layout::from_json` then refuses an old profile or revert point, instead of
loading it without the value.

## Rust idiom

Already in line: every member takes the shared clippy lints with
`lints.workspace = true`; there is no `anyhow`, `static mut`, `lazy_static` or
`once_cell`; `get_current_state` is Mutter's own method name. The one production
`unwrap` outside test fixtures is on a constant (`CONFIRM_TIMEOUT_SECS`). The
`expect` calls state invariants.

To change:

- **`#[allow]` without a reason.** Eight, listed by
  `git grep -n '#\[allow(' -- '*.rs'` leaving out `wayland/mod.rs`. Delete them
  all. Seven silence pedantic lints, which are not enabled. The eighth is
  `too_many_arguments` on `timings` in `randr/tests.rs`, which takes six
  parameters, under clippy's limit. The three on the generated protocol module
  have reasons and stay.
- **Several bools.** `flow::Options` (`yes`, `dry_run`, `can_ask`) and
  `apply::Options` (`yes`, `dry_run`) become one enum for how a change is
  answered: dry run, keep unasked, ask, cannot ask. `save::Options` (`force`,
  `yes`) becomes one for what may be replaced: ask, replace, force. The window's
  `busy` and `backend_gone` become one: idle, busy, gone.
- **A typed error for `layout_json`.** `read` and `write` return `String`; their
  two callers only need its text, but the cause is a `serde_json` or `JsonError`
  worth keeping as a source.
- **Blocking call in async code.** `Wlr::compositor` calls `sway::answers` and
  `niri::answers`, which use std sockets. Both move to tokio sockets under a
  timeout.
- **Paths as `String`.** `expand` in `kanshi/config.rs` builds include paths
  through `to_string_lossy` of `HOME`, variables and file names. It becomes
  `OsString`. The bug is in the backlog.
- **Test module in mid-file.** `randr/resources.rs` has production code after
  its test module. Move the module to the end.
- **Two module file styles.** `editor.rs` and `login.rs` have a directory beside
  them; every other module with children uses `mod.rs`.

Left as is:

- **`Confirm::confirm` blocks in async `apply::drive`**, on `recv_timeout`. By
  design, requests wait in their queue until the answer comes (`core/link.rs`).
- **Public items without `///` docs**, mostly in `randr/resources.rs` and
  `core/draw.rs`. These crates exist for the app, as for their errors below, and
  most items mirror a protocol. Document them when next changed.

Not audited: every `clone`, parameters that could borrow, and panicking indexes
on input, outside the files read in full.

## Slices

28 slices, in build order. Each is one coder and one review, with one commit for
each file, function or name. Moves come first, so later cuts read small files.
Slice 12 is the exception: it fixes a logged bug in the code slice 11 has just
moved.

Every move is proven the same way: old and new lines compared as sets, with only
`mod`, `use`, `impl` header, module doc and visibility lines differing; the test
names listed before and after with `cargo nextest list`, module paths left out;
then format, clippy and tests. Public paths are re-exported from where they
were. A cut is proven by putting the pieces back and comparing with the old
function.

A slice that adds a directory names the `scope-pr.py` rule that covers it.

### Moves

1. Module style: `editor.rs` to `editor/mod.rs`, `login.rs` to `login/mod.rs`.
   Rules: the shared-crate rule for `editor/`, `src/login/` for `login/`. Drop
   the `rel == "src/login.rs"` arm and its test.
2. `randr/plan.rs`. Keep `rotation`, `equivalent_rotation` and `transform`
   reachable under `randr::plan`, which `snapshot.rs`, `tests.rs` and a doc in
   `autorandr/mod.rs` name. Rule: `src/randr/`.
3. `gui` `window.rs`. Rule: the `dsplr-gui` crate's.
4. `kde/connection.rs`. First, in its own commit, cut the custom-mode half out
   of `Connection::apply`. Then move. The `unsafe fn` docs move with their
   functions. Rule: `src/kde/`.
5. `randr/x11.rs`. Keep the `#[doc(hidden)]` test hooks public at the same path.
   Update plan 04, which names `randr::x11::send`. Rule: `src/randr/`.
6. `backend` `lib.rs`. The `cfg_attr(…, expect(unused_variables))` attributes
   stay on their functions.
7. App `gui.rs`. In `scope-pr.py`, a `src/gui/` rule replaces the exact
   `src/gui.rs` match, and its test cases follow. Update plans 02 and 06, which
   name `gui.rs`, and `gui::next_try` in the backlog.
8. App `apply.rs`. Rule: none needed, `apply/` falls to the shared CLI rule.
   Update plan 02, which names `apply.rs`.
9. App `watch.rs` to `backoff.rs`. Update `watch::Backoff` in plans 02 and 05
   and the backlog.
10. App `profile.rs`. Rule: the shared CLI rule.
11. `persist` `kanshi/config.rs`.
12. The kanshi include paths: cut `expand` into variables and globs, then make
    them `OsString`, with a test on a non-UTF-8 `HOME`.
13. `persist` `hyprland/save.rs`. Its `include_str!` of the fixture is relative,
    so tests stay in `hyprland/`.
14. `core` `dialog.rs`. Re-export from `dsplr_core::dialog`.
15. `persist` `niri/mod.rs`.

### Cuts

16. X11 `read` and the RandR snapshot `entry`.
17. KDE `event` and `config`.
18. `Backend::persist`.
19. `run_loop`.
20. `draw_canvas` and `compare`.
21. The kanshi and autorandr `state` functions.
22. Hyprland `read_rules` and `merged`.
23. `classify_file`. The same paths must give the same decisions.

### Renames

24. The two flags, with their e2e tests, `watchdogs` in `tests/e2e/support.rs`,
    `CHANGELOG.md`, and plan 02 and the backlog, which name `--after`.
25. Constants, with the docs that name them (plans 02, 05, 06 and the backlog),
    and the CI environment variables, in `ci.yml`, `scope-pr.py` and its test.
26. Types, functions and test names.

### Idiom

27. The enums and the `layout_json` error, the `#[allow]` lines and the test
    module in `resources.rs`. Update plan 02's `thiserror` row, which says the
    library crates return typed errors. CLI and GUI behaviour must not change.
28. The wlr sockets. Detection of sway and niri must not change.

## What breaks silently

- **`scope-pr.py`.** Its app rule matches `src/gui.rs` exactly. After slice 7
  the files under `src/gui/` would fall to "shared CLI code" and run every
  desktop. `test_every_tracked_file_has_explicit_rule` only fails on an
  unrecognized path, so it will not catch a rule that widened or narrowed.
- **The flag rename.** `apps/dsplr/tests/{hyprland,sway,x11}_e2e.rs` pass
  `--confirm-timeout`. Those tests are `#[ignore]`d, so a miss shows only in CI.
- **The watchdog.** `watchdog_args` writes `--after` and `restore` parses it.
  They change in one commit, or the watchdog exits on a usage error and no
  revert follows.
- **The watchdog check in e2e.** `watchdogs` in `tests/e2e/support.rs` finds a
  watchdog by the exact argument `--after`. Left unchanged, it finds none, and
  every `no_watchdogs` check passes without checking.
- **The CI variables.** `scope-pr.py` reads `EVENT_NAME` with an empty default.
  A rename in one place only gives a full run that looks normal.
- **Paths that resolve relative to a file.** `include_str!` in the Hyprland
  writers and readers, `#[path = "../build/cdata.rs"]` in the backend's
  `lib.rs`, and the `#[path]` lines of the e2e tests.
- **`cfg` arms.** No CI job compiles the `not(unix)` or FreeBSD arms. A moved
  arm there is unchecked.
- **Docs that name files or symbols.** Each slice above says which.
- **Draw-list snapshots** are named by a string, not by the test name, so test
  renames do not orphan them.
- No log target, `module_path!` or exact test-name filter in CI depends on a
  moved path.

## Checks

For each slice: `cargo fmt --all -- --check`, clippy and tests of the touched
crates, and `python3 .github/scripts/test-scope-pr.py` when a path rule,
`ci.yml` or a script changes. Before landing: the full list in `AGENTS.md`.

Only CI can prove the desktop e2e tests (KDE, GNOME and `xorg` run only there),
the KWin two-step apply for custom modes, the aarch64 build and `cargo package`.
No job proves FreeBSD.

The `hyprland`, `x11` and `xorg` e2e jobs fail on `main`; the other five pass
(see the backlog). Slices 2, 5, 16, 18, 22 and 24 wait until they are fixed. The
rest need not.

## Order against other work

- The other plans are design docs. A refactor in an area goes before new work
  there, so milestone work waits for that area's slices.
- Backlog items on the GUI, KDE or X11 should not start while their file's move
  is in flight.
- Open pull requests 4 and 8 are dependency bumps. They touch manifests and the
  lockfile only, so they do not conflict.
- There is no unmerged branch of our own.

## Left alone and open decisions

Left alone:

- Names fixed outside: protocol constants, libxcvt's, D-Bus method names,
  `HOME`, `XDG_*` and `CARGO_*`.
- Pixel layout constants in `core` (`PAD`, `TILE_WIDTH` and the like): their
  modules say coordinates are logical pixels.
- `MAX_SIDE`, `HASH_HEX`, `MD5_HEX` and `dsplr-model`'s `modes.rs`: clear as
  they are.

Decisions for the owner. The first three are cheapest before the first release.

1. **`set` flags and layout fields.** `--vrr` sets `adaptive_sync` and `--pos`
   sets `x` and `y`. Keep the short names, or rename to match the fields. These
   are not config keys, so the flag rule does not bind them. Recommended: keep.
2. **`x11` as a second name of `randr`** in `--backend`. Keep it or drop it.
   Recommended: keep, since users know "X11".
3. **Mistyped keys.** A mistyped key in a layout file is ignored, while
   `config.toml` refuses one. Refusing it is a behaviour change of its own, and
   must still allow `version` and the store's own keys. Recommended: refuse.
4. **Module file style.** `mod.rs` moves two files; `x.rs` moves eleven and
   changes most backend path rules in `scope-pr.py`. Recommended: `mod.rs`.
5. **The red e2e jobs.** Fix them before slices 2, 5, 16, 18, 22 and 24, or land
   those on the line comparison and unit tests. Recommended: fix them first.
6. **`String` errors.** Many functions return `Result<_, String>` (list them
   with `git grep -nE 'Result<.*, String>' -- crates apps`). The rule asks typed
   errors of libraries meant for others. Recommended: these crates are the app's
   own, so the strings, which are text for the user, stay; only `layout_json` is
   typed.
7. **CI step variables.** The rule says every variable the project defines takes
   `DSPLR_`. The alternative is to exempt variables that live for one workflow
   step. Recommended: rename, as the rule reads.
8. **This plan's end.** Delete it when it ships, as the organisation rule says,
   although the numbered design docs are kept. Its number is not reused.
   Recommended: delete.
