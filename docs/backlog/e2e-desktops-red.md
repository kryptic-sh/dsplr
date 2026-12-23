# Three e2e desktops fail on `main`: `hyprland`, `x11`, `xorg`

2026-12-22

Red since 2026-12-21; all eight passed at c580533 and only CI commits landed in
between, so a newer package is likely (the entries install from the rolling Arch
cloud image). Not confirmed; no versions compared. The other five pass.

- `x11`: a fresh Xvfb starts at 1280x1024 though the harness passes 1920x1080,
  and lists no 1920x1080 mode. Looks environmental.
- `hyprland`: a current mode of 0x0 and a log that GBM buffers cannot be
  allocated, though the VM lists `/dev/dri/renderD128`; `dsplr apply` refuses.
  Looks environmental.
- `xorg`: only `watch_restores_the_profile_for_a_monitor_plugged_in` times out.
  Unexplained.

Run 51317975129 (56fab0b) still fails the same way. Start with the versions in
its `pacman.log`, Xvfb first. Pinning the image to a dated snapshot would tell a
package change from a dsplr bug. Fix before the first release: `CI` stays red
until then.
