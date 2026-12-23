# Accept or fix what a save loses or misreads

2026-11-09

Each drops or overrides something the user set.

- **Hyprland colour preset and bit depth** are read as in force. A rule the
  monitor cannot do (`cm = "hdr"` read as `srgb`, `bitdepth = 10` driven at 8)
  reads as the fallback, so a save drops it, and an apply can pin a resolved
  `cm = "auto"` or put back a preset another program changed. Fix: keep the old
  file's rule where the live value is a fallback, which also keeps a rule the
  user changed on purpose.
- **Comments on the lines above a kept `hl.monitor` call** are lost. Fix: keep
  them with the call.
- **niri's on-demand VRR** read as off (no window asking) is saved as off, and
  one turned always-on after an on-demand save is written on demand: neither
  wlr-output-management nor niri's IPC tells them apart. Fix: always keep the
  old node's on-demand, and `dsplr set --vrr off` can then not be saved.
- **A sway command kept for a monitor not connected**, named by identifier,
  beats the saved block for a port at startup once that monitor is plugged into
  it (not on a reload). Fix: drop such commands, losing that monitor's settings.
- **dsplr reads its own environment and the main config line by line**, so over
  ssh, with `--config`, or with includes and calls written unusually it saves
  beside another config or prints wrong advice; on Hyprland it can leave a
  default `cm` or `bitdepth` unstated, so the main config's value wins. Fix:
  read the compositor's environment and parse the configs.

Recommendation (not an answer): keep the comments (small, and the user's own
text) and leave the rest, since each fix overrides another choice of the user's
or needs a parser.
