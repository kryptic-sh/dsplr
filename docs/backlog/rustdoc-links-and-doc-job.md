# Broken rustdoc links, and no doc job in CI

2026-12-22

rustdoc reports broken intra-doc links in dsplr-core
(`Layout::place_beside_others`) and dsplr-persist (links to private items in the
Hyprland and niri writers). Fix them, then set `doc: 'true'` on the `linux`
job's `rust-checks`.
