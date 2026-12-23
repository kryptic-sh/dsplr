# `dsplr watch` fights desktops that restore on X11

2026-11-04

On Plasma on X11 detection picks `Randr`, whose `restores_on_hotplug` is false,
so `dsplr watch` runs without `--force` and fights KScreen, as it would Xfce's,
MATE's or Cinnamon's daemons, and plain `dsplr restore` does not check either.
Only `dsplr restore --login` and the X11 save check `login::OWN_RESTORE`. A
warning for `--backend randr` under KDE was designed and never built.

- (a) The watch checks `OWN_RESTORE` too on `Randr`.
- (b) `restores_on_hotplug` takes the desktop into account.
- (c) Leave it, and say so to the user.

Recommendation (not an answer): (b), since the watch already asks that method,
so these desktops get the refusal KDE and GNOME have on Wayland.
