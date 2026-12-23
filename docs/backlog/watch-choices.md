# Confirm the choices made for `dsplr watch`

2026-11-10

Each is built as said first; confirm or change.

- A hotplug restore is kept without asking, as `dsplr restore --yes` and kanshi
  do. Or the daemon opens the GUI's confirm dialog, so a restore that hides a
  screen reverts, at the cost of a window at every dock and a daemon that
  depends on the GUI.
- Messages go to stderr, which the compositor logs. Or log files under
  `$XDG_STATE_HOME/dsplr/logs/`, as first designed, which needs `tracing` and
  `tracing-subscriber`, for every command at once.
- After `RECONNECT_TRIES` failed tries to reach the desktop it exits `1`. Or
  polls for as long as it runs.

Recommendation (not an answer): confirm all three.

- **Kept unasked** carries a real risk: once kept, the watchdog stands down, so
  a restore that blanks the screen stays, and a user who sees nothing cannot
  type `dsplr restore --revert` ([step 5](../design.md#apply-confirm-revert)).
  Still, a dialog would open at every dock for a profile already saved or
  imported for those monitors. If that risk is not acceptable, take the dialog.
- **stderr** reaches the compositor's log already; log files need two new
  dependencies.
- **Exit** because a desktop unreachable after those tries is taken to be gone,
  and polling for good would leave a process behind an ended session. The known
  exception is [a Hyprland restart](watch-after-hyprland-restart.md).
