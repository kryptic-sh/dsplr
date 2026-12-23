# KDE and GNOME behaviour not observed

2026-11-04

- GNOME's physical layout mode: reading, drawing and applying it are unit-tested
  only. The editor's scale steps there still offer the mode's listed scales.
- GNOME's `rgb-range`, underscanning and colour mode (virtual monitors have
  none).
- Cinnamon's Muffin (`org.cinnamon.Muffin.DisplayConfig`): whether the backend
  serves it.
- GNOME on X11, and which release dropped it; Mutter refusing D-Bus
  configuration by policy (classified from its source); GNOME Shell's dialog and
  timeout on a real session.
- The GNOME session check behind a Wayland proxy (GNOME is not found) and under
  an X11 window manager nested in GNOME, which inherits `XDG_CURRENT_DESKTOP`.
- KDE's own confirm timeout, against dsplr's default.
- Whether Mutter keeps the order of mirrored monitors dsplr sends.
- KWin's timings drifting when a custom mode list is sent again.
- `--backend` on a KDE or GNOME session.
- `dsplr watch --force` on KDE and GNOME, and the refusal checked again after a
  reconnect into one of them.
- Make names matching a profile saved on GNOME or X11 against Hyprland or sway
  on one real monitor (`PnpNames::make` is checked against libdisplay-info's
  source only). A system without hwdata keeps codes.
