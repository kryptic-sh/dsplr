# Starting at login

`dsplr watch` restores the matching profile whenever the connected outputs
change, and once when it starts, so it also replaces `dsplr restore --yes` in an
autostart. dsplr installs none of these lines.

| Desktop               | Line                                                                                    |
| --------------------- | --------------------------------------------------------------------------------------- |
| Hyprland (Lua config) | `hl.on("hyprland.start", function () hl.exec_cmd("dsplr watch") end)` in `hyprland.lua` |
| Hyprland (hyprlang)   | `exec-once = dsplr watch` in `hyprland.conf`                                            |
| sway                  | `exec dsplr watch` in sway's config                                                     |
| niri                  | `spawn-at-startup "dsplr" "watch"` in `config.kdl`                                      |
| river                 | `dsplr watch &` in `init`                                                               |
| labwc                 | `dsplr watch &` in `autostart`                                                          |
| Wayfire               | `watch = dsplr watch` under `[autostart]` in `wayfire.ini`                              |
| i3                    | `exec --no-startup-id dsplr watch` in i3's config                                       |
| bspwm                 | `dsplr watch &` in `bspwmrc`                                                            |
| An XDG autostart      | a `~/.config/autostart/dsplr-watch.desktop` with `Exec=dsplr watch`                     |
| KDE Plasma, GNOME     | not needed: the desktop restores its own layouts (`dsplr watch --force` if not)         |

None of the lines has been run from a compositor's own autostart. The Hyprland
Lua one follows the autostart example in 0.57.2's default config; the others are
each compositor's usual form.
