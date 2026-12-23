# GUI paths not run or not looked at

2026-11-10

- Clicks: dragging, drop-downs, checkbox, number and text fields, the profile
  picker and Restore, Revert, Refresh, the dialogs' buttons, tooltips.
- From the keyboard in a window: arrows inside an open list, typing into a field
  reached by Tab, the drag-values; the focus ring.
- On screen: the message log, KDE's long confirm line (it may be cut off).
- The confirm's one-toplevel fallback (every tested compositor has panels).
- Identify: the window's path has no test, nor the case where every panel is
  refused. Which of connector or position named each panel was not observed.
- A watch ending and reopening in the GUI (only `gui::next_try` is tested).
- The GUI on niri, Hyprland, KDE, GNOME and X11.
