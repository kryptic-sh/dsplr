# wlroots compositors not run, or only headless

2026-11-04

- sway on real hardware: naming by identifier (checked by hand on headless
  only), `mode --custom` on a DRM output, `adaptive_sync` taking effect, an
  identifier with punctuation such as a comma.
- niri on real hardware: a saved `mode`, `mode custom=true`, `transform`, `off`
  and VRR (only `niri validate` and golden tests; what an on-demand output
  reports is unseen), and identifiers and kept nodes (unit tests only).
- river, labwc and Wayfire.
- COSMIC: whether its own `cosmic-output-management` extension is needed and
  whether it saves outputs itself, which would change how it persists.
- `dsplr restore` from a real compositor's autostart (river, labwc, niri).
- Whether nwg-displays writes sway settings dsplr does not (`scale_filter`,
  `power`), so that replacing its `outputs` takes `--force`.
- What the KDE check's extra Wayland connection costs each command on wlroots.
  Sharing it is not simple: a connection is typed by the protocol it follows.
