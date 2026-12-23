# Whether the fallback rule belongs in `Layout`

2026-11-04

A save keeps every Hyprland `output = ""` call and sway `output *` command of a
file it can read, and says so (`Saved::kept_catch_all`), but never writes one:
`dsplr list`, the GUI and profiles cannot show or set it.

- (a) Keep it in the saved file (built). No backend reports one live and no live
  apply but Hyprland's `eval` could set one.
- (b) A `Layout::fallback` (mode rule, scale, enabled), read from those files,
  carried in profiles and the JSON form, edited in the GUI, and `Unsupported` on
  niri, KDE and GNOME, and on sway for a mode rule other than preferred.

Hyprland's is covered by unit tests only; sway's also by `sway_e2e`. niri's lack
of one is from how niri matches names, not from a test of `output "*"`.

Recommendation (not an answer): (a), until dsplr should set the rule rather than
keep the user's.
