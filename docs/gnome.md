# GNOME

The `gnome` backend's module docs say how Mutter treats each `DisplayConfig`
method. These facts are Mutter 51.1's and GNOME Shell 51.1's, read in their
source.

## What GNOME allows

- A `temporary` or `persistent` apply cancels a Mutter confirmation still
  waiting, so applying with dsplr while GNOME Shell's dialog is up drops that
  save (not seen).
- Mutter offers no layer-shell, so the confirm is one toplevel dialog, which
  GNOME places (the revert watchdog covers one that lands on a dark screen), and
  identify is unsupported.
- Mutter 51.1 has no X11 backend. Its native backend defaults to the logical
  layout mode; the physical one comes from a `monitors.xml` that says so or a
  client that sets it.
- dsplr never writes `monitors.xml` itself.

## Declined

- **Identify by taking a bus name GNOME Shell trusts:** Shell answers
  `ShowMonitorLabels` only for callers owning `org.gnome.Settings` and two other
  names (`DBusSenderChecker`). Owning one would pass dsplr off as GNOME
  Settings, and break the real one while it runs.
