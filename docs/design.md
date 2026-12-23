# Design

dsplr replaces nwg-displays, which covers only Hyprland and sway, is Python and
GTK, and writes its output file whole. The editing surface follows nwg-displays;
the safety behaviour follows GNOME's and KDE's display settings: a change that
blanks a screen reverts on its own. The name follows the house pattern (`pikr`,
`tmxr`): the word without its vowels and an `r` ending.

## How it is built

- **Linux only**, Wayland and X11. crcbl's shell covers both, so one GUI serves
  every desktop (the owner's call, 2026-11-04: "crcbl for the UI, just like pikr
  and lyr").
- **Each desktop through its own interface**, never through another tool's CLI
  (`wlr-randr`, `kscreen-doctor`, `xrandr`, `gnome-randr`).
- **dsplr writes only files of its own**, which the user's config includes. It
  never edits a hand-maintained config.
- **State changes are pushed** by the desktop, not polled for.
- **One `Layout`** (`dsplr-model`) is what every front end, backend and saved
  format converts to and from. A setting only one desktop has is an optional
  field of it, gated by `Capabilities`: adding a desktop or a format adds a
  conversion, never a field in the GUI.
- **`dsplr-model`, `dsplr-core` and `dsplr-config` have no platform code**, and
  `dsplr-persist` only the execute-bit check of autorandr's hook scripts, so
  geometry, writers and editor are tested without a display.
- **Backends are an enum**, not a trait object: the set is closed. One that
  cannot do something returns `Unsupported` with why, never a silent no-op.
- **What crcbl lacks is raised in crcbl**, not worked around in dsplr.

## Apply, confirm, revert

One flow (`dsplr_core::flow`) for both front ends. Code cites these step
numbers.

1. Validate the layout against the backend's capabilities.
2. Test it where the backend really can (wlroots, GNOME). Hyprland's test is a
   stub that always succeeds, and KDE and X11 have none, so there the step is
   skipped, and `--dry-run` says it validated locally only.
3. Write the current layout as the revert point,
   `$XDG_STATE_HOME/dsplr/revert.json`, start the revert watchdog, then apply.
4. Where the change can hide or move a screen (mode, position, scale, transform,
   enable, an output added or missing, or GNOME's layout mode), ask to keep it,
   with a timeout.
5. Revert on no answer or a no. If dsplr dies or hangs, the watchdog, a detached
   `dsplr restore --revert --after <secs> --token <token>`, reverts: a file
   alone would revert nothing, since a user with a blank screen cannot type the
   command. `dsplr restore --revert` by hand asks nothing, on purpose.
6. Read the layout back until it shows what was asked; this comes after the
   apply, before the question of step 4. KDE and Hyprland have no serial, so
   only this catches a change made by something else meanwhile. A difference is
   shown, never silently overwritten.
7. Saving is separate (`dsplr save`), and applying without saving is a valid
   choice, except where the desktop saves every apply itself (KDE).

## Dependencies

- Wayland: crcbl's scanner and `crcbl-wayland`, rather than `wayland-client`
  (the owner's call, 2026-11-04).
- X11: `crcbl-x11`, rather than `x11rb` (the owner's call, 2026-11-11), and a
  RandR client of its own rather than one inside crcbl-shell, so that games do
  not carry the set path.
- A current-thread tokio runtime on the backend thread (the owner's call,
  2026-11-04).

## Scope

X11 needs RandR 1.3, and a Wayland compositor must offer one of the protocols
dsplr speaks (Weston and Mir offer none). Colour calibration, ICC profiles,
brightness and gamma are other tools' for now.

## Declined

- **wayr for the GUI:** Wayland only, so it cannot serve X11 window managers
  (the owner's call, 2026-11-04).
- **Windows and macOS:** their own display settings cover this.
- **Per-output scale on X11 through CRTC transforms** (`xrandr --scale`): it
  blurs and costs performance.
- **Live screen previews in the canvas** (as wdisplays has): a screencopy path
  and frame copies for little help in arranging. Revisit if asked.
- **`dsplr set` moving neighbouring outputs** (the owner's call, 2026-11-13):
  `set` changes only the output it names, as a script or keybind expects.
  Validation refuses or warns about the overlap or gap it leaves.
- **TOML layout and profile files** (the owner's call, 2026-11-13):
  `dsplr list --json`, `dsplr apply` and the profile store share one JSON form.
  TOML would need a `toml` dependency and a second form, and has no `null`.
- **The `similar` crate for `dsplr save`'s diff** (the owner's call,
  2026-11-13): `dsplr_persist::diff` is small and tested.
