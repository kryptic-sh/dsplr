# Settings designed and not built

2026-11-04

- **Custom modes on Hyprland.** The design listed them, as nwg-displays has
  them. Hyprland's `Capabilities` leave `custom_modes` off, so the panel locks
  the field and a mode the output does not list is refused.
- **Naming Hyprland outputs by connector.** The owner answered (2026-11-04):
  `desc:` by default, with a GUI toggle to name them by connector as
  nwg-displays does, saved in `config.toml`. `MonitorNaming::Connector` exists,
  but the save always uses `Description` (`hyprland/save.rs`'s `NAMING`) and
  there is no toggle or setting.
- A theme and a persistence mode in `config.toml`: neither is read.
