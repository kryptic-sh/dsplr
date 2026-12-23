# `--backend` on a Hyprland session, and aliases

2026-11-10

A named backend is checked alone, so `--backend wlr` drives Hyprland through
`wlr-output-management`: the test step is Hyprland's stub, what it applies stays
beside the monitor rules, and saving is refused. Not run on Hyprland.

- (a) Allow it (built): the flag is for testing, and the user asked for that
  backend by name.
- (b) Refuse `wlr` and `kde` while `HYPRLAND_INSTANCE_SIGNATURE` is set (exit
  `6`).

The flag takes the backends' names only; `sway` and `niri` are usage errors.

- (c) Keep it so: an alias would read as checking the compositor, which `wlr`
  does not.
- (d) Add the aliases.

Recommendation (not an answer): (a) and (c), since the flag overrides detection
only when the user asks, and an alias would promise a check.
