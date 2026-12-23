# X11 reads do not probe for new monitors

2026-11-12

`randr::x11` reads with `GetScreenResourcesCurrent`, which asks the driver
nothing, so on a driver without hotplug detection a new monitor shows only after
something else probes (as `xrandr` does). What probing costs depends on the
driver and was not measured.

- (a) Never probe (built).
- (b) Probe on an explicit refresh only (the GUI's, a `dsplr list --probe`).
- (c) Probe on every read.

Recommendation (not an answer): (b), since the cost is then paid only when the
user asks to look again.
