# autorandr profiles named by connector keep X's names

2026-11-11

An output `dsplr profile import autorandr` names by its connector (no serial, or
no EDID in `setup`) keeps the X driver's name: `HDMI-1` from modesetting,
`HDMI1` from intel, `HDMI-A-0` from amdgpu. Wayland desktops use the kernel's
(`HDMI-A-1`), so the profile restores there only where they agree. autorandr
does not record the driver.

- (a) Map names by driver conventions.
- (b) Ask at import.
- (c) Leave such profiles to the X11 backend (built, said in the CHANGELOG).

Recommendation (not an answer): (c), since with no driver recorded a mapping
would guess which port is which.
