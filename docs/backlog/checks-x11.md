# X11 behaviour not tested

2026-11-12

- A watch after the server goes away: the harness has one server and owns it.
- The planner's multi-CRTC cases beyond two outputs (a CRTC search that moves an
  output, CRTCs running out), the flipped-transform mapping and panning are
  checked against xrandr's and the X server's source, not a real server.
- Under a real i3 or bspwm.
- FreeBSD is not compiled, here or in CI.
- `login::OWN_RESTORE` against the desktops it names: listed from what each is
  known to ship. One missing gets an autostart entry that fights its restore.
