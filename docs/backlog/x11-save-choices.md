# Confirm the choices made for saving on X11

2026-11-12

Made without the owner (`dsplr_persist::login`); confirm or change.

- The profile is named by the connected outputs' identities, with a hash name
  when the user has a profile of that name or one is kept for other outputs. Or
  refuse a plain `dsplr save` and require `--profile`.
- The autostart entry is written with no confirm of its own, as every file a
  save writes is, and named in the save's output. Or ask first.
- Desktops that restore their own layout (`login::OWN_RESTORE`) get no entry. Or
  write it everywhere and let the user remove it.
- i3's and bspwm's lines take `dsplr` from `PATH`. Or the absolute path the
  autostart entry uses.
- i3 and bspwm are found only by `XDG_CURRENT_DESKTOP`; unset, as under
  `startx`, the entry is written and both lines are shown. Or look for the
  running window manager.

Recommendation (not an answer): confirm all as built, since each either says
what it did or leaves the user a line to add.
