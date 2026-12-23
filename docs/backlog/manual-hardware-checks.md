# The milestones' checks on real desktops

2026-11-04

Every milestone's code is built, save what is
[designed and not built](planned-settings-not-built.md). These exit checks are
the owner's, on real hardware. dsplr has not been run on the owner's desktop
(only after the headless suite passes, and with the owner's go-ahead).

- Hyprland: apply, revert and save by hand.
- The owner switches from nwg-displays.
- sway or niri, KDE Plasma, GNOME and i3: the checklist below.

The checklist, per backend: hotplug a monitor while the GUI is open, apply a
mode the monitor rejects, let a confirm time out, kill dsplr mid-confirm and run
`dsplr restore --revert`, save and reboot.

- (a) All of them before v0.1.0.
- (b) Hyprland's and the switch before v0.1.0, the other desktops as machines
  allow.

Recommendation (not an answer): (b), since the MVP's aim is the owner's Hyprland
machine, and the other desktops have their e2e in CI. There `x11` and `xorg`,
which cover i3's backend, are [red today](e2e-desktops-red.md), and need to be
green before the tag.
