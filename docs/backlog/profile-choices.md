# Confirm the choices made for profiles

2026-11-10

Each is built as said first; confirm or change.

- `dsplr restore` without a name and with no matching profile exits `7`. Or `0`,
  and a script cannot tell "nothing to do" from "restored"; or `1`, as a
  failure.
- An unattended restore needs `--yes`. Or imply it with no terminal, making
  restore the one command where that means keep.
- Replacing a profile takes `--yes`, `--force` or a yes after a diff, and a
  hand-edited one is replaced like any other (JSON has no header). Or keep a
  hash beside it.
- A name is ASCII letters and digits, spaces, `-`, `_`, `.`, at most 200 bytes.
  Or anything that is a file name.
- Twins with one EDID identity saved on ports no longer connected pair in the
  order listed, which may swap their settings. Or refuse.
- A desktop-specific value the desktop lacks is refused unless neutral (exit
  `3`): a `wide` preset or overscan on sway, and `primary = true` from GNOME or
  KDE on wlroots and Hyprland. Or take the live value and say so.

Recommendation (not an answer): confirm the first five.

- Exit `7` lets a script tell "nothing to do" from a restore and from a failure.
- `--yes` keeps "no terminal" from meaning "keep" in restore alone.
- A yes after the diff shows what is lost; a hash beside the file is one more
  file to keep in step.
- Every name allowed is a safe file name, and widening the set later breaks no
  saved profile, while narrowing it would.
- Refusing would make a twins' profile unusable once cables move; a swap shows
  on screen, and saving the profile again fixes it.

For the last, drop `primary` with a note where the desktop has none, since the
whole profile is now refused over a setting that means nothing there.
