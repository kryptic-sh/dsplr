# Saved and reported niri scales

2026-11-10

- A scale arrives as a `wl_fixed`, so one niri holds as `1.333333` is read, and
  saved, rounded to a 256th, which niri applies on reload. Reading
  `logical.scale` from niri's IPC would keep it exact. The rounding was not
  observed on niri.
- `dsplr set winit --scale 1.1` on a nested niri 26.04 reads back 281/256, not
  the 282/256 sent, so it is reported as not taken. Why niri picks it was not
  looked into.
