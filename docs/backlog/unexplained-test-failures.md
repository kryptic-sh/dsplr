# Test failures not explained

2026-11-04

- `gui_e2e` hung twice in CI (2026-11-10, runs 42793558495 and 42798488907)
  after `swaymsg create_output`'s reply, until the VM's limit; not reproduced
  locally, and the next run passed. The likeliest wait was the window's exit
  after `q`, turned into the quit prompt by a pending edit. Every wait is now
  bounded and prints sway's windows, the layout and `gui.log`.
- `hyprland_e2e` failed once locally (2026-11-04), its output cut off before the
  panic; the next 27 runs passed. Keep the whole log if it recurs.
- office-pikr reported that `wtype` keys do not trigger Hyprland binds under
  `headless-hyprland.sh`. Not reproduced; dsplr's tests send no input there.
