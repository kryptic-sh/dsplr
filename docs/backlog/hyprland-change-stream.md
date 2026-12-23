# The Hyprland watch misses monitor rules changed by others

2026-11-10

The GUI follows `.socket2.sock` (monitor added or removed, config reloaded).
Hyprland sends no event for a rule set with `eval` or `keyword` (0.57.2,
asserted by `a_watch_follows_reloads_and_hotplug`), so another program's change
shows only on Refresh or after the window's next request.

- (a) Keep `socket2` (built).
- (b) Follow `wlr-output-management`'s `done` events, which see any change
  (`Watch::Wlr` does it on wlroots), at the cost of a second connection and the
  GUI depending on Hyprland's protocol support.
- (c) Both.

Recommendation (not an answer): (a), since only another program's live change is
missed, and Refresh shows it.
