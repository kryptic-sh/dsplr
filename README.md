# dsplr

Display settings editor for Linux, a replacement for nwg-displays. Rust binary.

[![CI](https://github.com/kryptic-sh/dsplr/actions/workflows/ci.yml/badge.svg)](https://github.com/kryptic-sh/dsplr/actions/workflows/ci.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Drag monitors into place, set their mode, refresh rate, scale, rotation and
adaptive sync, apply with a keep-or-revert timer, and save. One tool on
Hyprland, sway, niri, river, labwc, Wayfire, KDE Plasma, GNOME and X11 window
managers. Drawn on the GPU through [crcbl](https://github.com/kryptic-sh/crcbl).
Part of the [kryptic.sh](https://kryptic.sh) suite.

## Desktops and persistence

`dsplr` detects the running desktop automatically (or takes `--backend <name>`)
and persists layouts where each desktop reads them:

| Desktop                          | Backend       | Persistence (`dsplr save`)                                                                                                        |
| -------------------------------- | ------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Hyprland (0.55+ Lua config)      | `hyprland`    | Writes managed `monitors.lua` beside `hyprland.lua` (imports existing nwg-displays `monitors.lua`)                                |
| sway                             | `wlr`         | Writes managed `outputs` beside sway's config                                                                                     |
| niri                             | `wlr`         | Writes managed `outputs.kdl` beside `config.kdl` (reloaded immediately by niri)                                                   |
| river, labwc, Wayfire (wlroots)  | `wlr`         | Saved as named profiles (`dsplr save --profile <name>`) and restored via `dsplr restore` / `dsplr watch`                          |
| KDE Plasma 6 (Wayland)           | `kde`         | KWin persists each layout it applies itself                                                                                       |
| GNOME (Wayland)                  | `gnome`       | Mutter writes `monitors.xml` once confirmed through GNOME Shell's keep-or-revert dialog                                           |
| X11 window managers (RandR 1.3+) | `randr`/`x11` | Saves to dsplr's profile store with an XDG autostart entry (`dsplr restore --login`), or prints the startup line for i3 and bspwm |

[Starting at login](docs/autostart.md) has the line that starts `dsplr watch` on
each desktop.

## Status

**Pre-release.** All backends (Hyprland, wlroots, KDE Plasma 6, GNOME, X11
RandR), the GPU GUI, CLI, profile store, hotplug daemon (`dsplr watch`), and
release packaging are built and covered by CI end-to-end tests. Remaining before
the first tagged release (`v0.1.0`): manual hardware verification on target
desktops and external release channel setup.

The design lives in [docs/design.md](docs/design.md), the plans in
[docs/plan/](docs/plan/README.md), and what is still open in
[docs/backlog/](docs/backlog/README.md).

## Installing

> **Note:** `dsplr-bin` (AUR), crates.io, and GitHub Releases go live with the
> first tagged release (`v0.1.0`) once manual hardware checks finish. Until
> then, install from source below.

```sh
# AUR (Arch Linux) — live on v0.1.0
yay -S dsplr-bin

# crates.io — live on v0.1.0
cargo install --locked dsplr

# From source (works today; MSRV Rust 1.98)
cargo install --path apps/dsplr
```

Once tagged, prebuilt Linux tarballs for `x86_64` and `aarch64` (`glibc 2.28+`)
will be published on
[GitHub Releases](https://github.com/kryptic-sh/dsplr/releases) with a `.sha256`
checksum beside each archive. Each release archive bundles the `dsplr` binary,
shell completions (`bash`, `zsh`, `fish`, `nushell`), and the man pages
(`man/dsplr.1` and one for each subcommand).

**Runtime libraries:** `dsplr` links only glibc and libgcc and opens the
following libraries at run time via `dlopen`:

- **GUI and Wayland:** Wayland client (`libwayland-client`), the Vulkan ICD
  loader (`vulkan-icd-loader`) with a Vulkan driver (e.g. `vulkan-radeon`,
  `vulkan-intel`, `nvidia-utils`), `libxkbcommon`, and `fontconfig`.
- **X11 (RandR backend and X11 GUI):** `libxcb`, `libxkbcommon-x11`, and
  `xcb-util-cursor`.

For cross-desktop profiles, `dsplr` also optionally reads monitor PNP vendor
names from `hwdata` (`/usr/share/hwdata/pnp.ids`).

## Using it

Running `dsplr` with no subcommand opens the GUI. Every other command drives the
same backends and confirm/revert flow from the terminal:

| Command                                                     | Does                                                                                                                                                        |
| ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `dsplr`                                                     | Open the GUI                                                                                                                                                |
| `dsplr list [--json]`                                       | Show connected outputs, available modes, and current state                                                                                                  |
| `dsplr backend`                                             | Show the detected backend, what was checked, and its capabilities                                                                                           |
| `dsplr set <output> …`                                      | Edit one output (`--mode`, `--pos`, `--scale`, `--transform`, `--vrr`, `--enable`/`--disable`, `--mirror`/`--no-mirror`) and apply through the confirm flow |
| `dsplr apply <file>`                                        | Apply a layout JSON file (as written by `dsplr list --json`) through the confirm flow                                                                       |
| `dsplr save [--force] [--yes] [--profile <name>]`           | Persist the current layout natively, or as a named profile in `$XDG_CONFIG_HOME/dsplr/profiles`                                                             |
| `dsplr restore [<name> \| --revert \| --login]`             | Apply the named or matching saved profile; `--revert` restores the last revert point; `--login` runs the X11 autostart restore                              |
| `dsplr profile list\|show\|rm`                              | List (`--json`), inspect (`--json`), or delete saved profiles                                                                                               |
| `dsplr profile import <kanshi\|autorandr> [path] [--force]` | Import profiles from kanshi or autorandr into dsplr's profile store                                                                                         |
| `dsplr watch [--force]`                                     | Stay running and restore the matching profile whenever the set of connected outputs changes (refused on KDE and GNOME without `--force`)                    |
| `dsplr identify`                                            | Show each output's name and description on its monitor until timeout or click                                                                               |
| `dsplr --completions <shell>`                               | Print shell completions (`bash`, `zsh`, `fish`, `powershell`, `elvish`, `nushell`) and exit                                                                 |
| `dsplr --man`                                               | Print the roff man page and exit                                                                                                                            |
| `dsplr --man-dir <dir>`                                     | Write `dsplr.1` and a man page for each subcommand into a directory and exit                                                                                |

Common flags:

- `--backend <name>` (global): force a backend instead of auto-detecting
  (`hyprland`, `kde`, `gnome`, `wlr`, `randr`, or `x11`).
- `--yes` (`set`, `apply`, `restore`): keep the change without prompting (a
  revert point is still written for `dsplr restore --revert`).
- `--dry-run` (`set`, `apply`, `restore`): validate the layout and run the
  desktop's test path where supported without applying it.

### GUI keybindings

The canvas is mouse-first for dragging, and every action also has a default key:

| Key             | Action                                           | `[keys]` name                                  |
| --------------- | ------------------------------------------------ | ---------------------------------------------- |
| `Tab` / `S-Tab` | Select next / previous output                    | `select_next` / `select_previous`              |
| `h j k l`       | Nudge selected output by one snap step           | `nudge_left` / `_down` / `_up` / `_right`      |
| `H J K L`       | Move selected output to touch its neighbour      | `touch_left` / `_down` / `_up` / `_right`      |
| `r` / `R`       | Rotate clockwise / counter-clockwise             | `rotate_clockwise` / `rotate_counterclockwise` |
| `+` / `-`       | Next / previous scale (also keypad `+` / `-`)    | `scale_up` / `scale_down`                      |
| `space`         | Enable / disable selected output                 | `toggle_enabled`                               |
| `i`             | Identify monitors                                | `identify`                                     |
| `p` / `F6`      | Move keyboard focus into / out of property panel | `panel`                                        |
| `m`             | Show / hide recent messages                      | `messages`                                     |
| `a` / `s`       | Apply / save                                     | `apply` / `save`                               |
| `u` / `C-r`     | Undo / redo                                      | `undo` / `redo`                                |
| `q` / `Esc`     | Quit (asks if there are pending edits)           | `quit`                                         |

## Configuration

`dsplr` reads `~/.config/dsplr/config.toml`
(`$XDG_CONFIG_HOME/dsplr/config.toml`). Every setting is optional and a missing
file uses the defaults. Unknown tables, unknown keys, invalid values, or
duplicate key bindings are rejected with an error rather than ignored.

```toml
[confirm]
# Seconds before an unconfirmed change reverts (default: 20; 0 is rejected).
timeout_secs = 20

[keys]
# Rebind any action from the GUI keybindings table above; unlisted actions keep
# their defaults.
nudge_left = ["Left", "h"]
redo = ["C-y"]
```

Key specs in `[keys]` accept a character (`h`, `H`, `+`), `space`, `F1`–`F12`,
or a named key (`Tab`, `Escape`, `Return`, `BackSpace`, `Delete`, `Left`,
`Right`, `Up`, `Down`, `Home`, `End`, `PageUp`, `PageDown`, `KP_Add`,
`KP_Subtract`), optionally prefixed with `C-` (Ctrl), `A-` (Alt), or `S-`
(Shift, for named keys such as `S-Tab`; Shift is written directly on characters
like `H`).

## Shell completions and man pages

`dsplr-bin` installs completions and the man pages automatically, and release
archives bundle them alongside the binary. When building from source, generate
them directly from `dsplr`:

```sh
# Bash
dsplr --completions bash > ~/.local/share/bash-completion/completions/dsplr

# Zsh
dsplr --completions zsh > ~/.local/share/zsh/site-functions/_dsplr

# Fish
dsplr --completions fish > ~/.config/fish/completions/dsplr.fish

# Also supported: powershell, elvish, nushell

# Man pages: dsplr.1 and one for each subcommand
mkdir -p ~/.local/share/man/man1
dsplr --man-dir ~/.local/share/man/man1
```

## License

MIT. See [LICENSE](LICENSE).
