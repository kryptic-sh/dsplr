# `dsplr watch` gives up after a Hyprland restart

2026-11-10

A new instance has its own `HYPRLAND_INSTANCE_SIGNATURE`, and the watch keeps
the old one from its environment, so it gives up after its tries. Not observed;
usually the session ends with Hyprland. Finding the newest instance under
`$XDG_RUNTIME_DIR/hypr/` would fix it.
