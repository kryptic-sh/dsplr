# Testing

Each desktop's e2e test runs under its harness, `tests/e2e/headless-<name>.sh`,
whose header says how it is kept off the desktop session. A new integration test
is shown to fail with the apply step stubbed out before it is trusted.

## Where they run

The KDE and GNOME e2e run only in CI: the owner's machine has neither
`kwin_wayland` nor `mutter`. The Hyprland e2e nests Hyprland in `kwin_wayland`,
so it runs only in CI too, in a VM with a virtio GPU.

## Harness behaviour

- **Headless sway needs one keyboard held for the whole session.** It has none
  of its own, so each `wtype` call's keyboard is the seat's only one; sway can
  handle the press before the client has the keyboard, which then reports the
  key as held at `enter`, and crcbl ignores those (a race in `wtype`, cause
  found 2026-11-10). Focus flips with each `wtype` call and a release can arrive
  without its press.
- `wtype` types a space between its positional arguments, and space turns the
  selected output on or off: send keys as one argument or by name.
- Headless sway lists one made-up mode per output (its current size, refresh 0)
  and none for an output that is off, so `dsplr set --enable` needs `--mode`
  there.
- sway numbers each new headless output afresh: after unplugging `HEADLESS-3`
  the next is `HEADLESS-4`, and its description's number need not match.
- sway applies a config reload after `swaymsg reload` answers, so the e2e polls
  (`sway_support::reload_until`).
- Adaptive sync on a headless sway or Hyprland output is accepted and stays off.

## What the harnesses do not reach

- xf86-video-dummy 0.4.1 has no rotation or reflection, EDID or panning, and an
  output turned off stays connected, so unplugging is not tested on X11.
- Nothing outside KWin adds a virtual output, so KDE hotplug is not tested.
- No pointer injector is installed and headless sway has no pointer, so no click
  reaches a window: dragging and the panel's widgets are covered by
  `dsplr-core`'s editor and hit-region tests and the window's tests against
  crcbl's headless shell.
- Beyond the draw-list snapshots, what crcbl renders is not checked.
- No test shows what a real monitor does with a mode it lists but cannot show.
- The KWin, Mutter and niri tests have no independent reader to cross-check
  dsplr's view (`kscreen-doctor`, `gnome-randr`, `wlr-randr` were planned);
  other desktops' tests use `swaymsg`, `hyprctl` and `xrandr`.

Checks still to be made are in the [backlog](backlog/README.md).
