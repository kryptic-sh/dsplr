# Adaptive sync on GNOME

2026-11-10

Mutter 51.1 lists a variable-refresh mode as a mode of its own
(`refresh-rate-mode` `variable`), so dsplr shows it as a second mode of the same
size and refresh, and refuses `adaptive_sync`. Mapping it means reading
`refresh-rate-mode` into `Mode`, or into `AdaptiveSync` by which mode is
current. Not designed.
