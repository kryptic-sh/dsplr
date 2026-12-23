# Confirm the GUI's and the confirm's defaults

2026-11-04

Guesses, not any desktop's rules; each is built as said first.

- The confirm timeout is Mutter's (`CONFIRM_TIMEOUT_SECS`). Or another.
- Where a mode lists no scales, quarter steps 0.5 to 3, or whole 1 to 3; a typed
  scale is still taken. Or Hyprland's clean scales.
- `NUDGE_STEP` and `SNAP_DISTANCE`. Or other values.
- `H J K L` move only to an output sharing some of the span across, and stop at
  a neighbour already touched. Or reach diagonal ones and jump past.
- The overscan steps (`OVERSCANS`). Or every percent, as KDE's settings offer.
- The window's Replace does what `dsplr save --force` does, for a hand-edited
  file too, after showing why and the diff. Or ask a second, stronger answer.
- A key that moves an output can leave it at a negative position, where the
  backend takes one. Or lift the layout after key moves too, which shifts every
  other output, as a drag's release does.

Recommendation (not an answer): confirm all as built. Scales, steps, snapping,
moves and positions show in the window before anything is applied, and Replace
shows its diff before writing. The confirm timeout only starts after the apply;
keep it as the wait GNOME users already get.
