# A snapshot has no place for read-only facts

2026-11-12

- A CRTC with a transform (`xrandr --scale 2x2`) shows its mode's size in
  `dsplr list` and the GUI, not the area it covers, and nothing says so until an
  apply is refused (`PlanError::Transformed`).
- X11's `vrr_capable` says whether a monitor could run variable refresh, not
  what is set, so adaptive sync reads as unknown and any value is refused.

- (a) Give the model a note or read-only value on an output.
- (b) Leave the model as it is.

Recommendation (not an answer): (a), at least for the scaled CRTC, since
`dsplr list` shows a size that is wrong.
