# Hyprland

The backend reads `j/monitors all` over the IPC socket and applies everything
through `eval` of `hl.monitor` calls. It holds no `wlr-output-management`
connection.

## What Hyprland does

- Its `wlr-output-management` `test` is a stub that always succeeds
  (`src/protocols/OutputManagement.cpp`).
- `eval` and protocol applies compose, the later one deciding (0.57.2, CI run
  42763145431, asserted by `an_eval_mirror_meets_a_protocol_apply`): a protocol
  apply keeps a mirror set through `eval`, and a later `eval` wins over a
  position the protocol set. v0.56.2's `applyWlrOutputConfig` stores protocol
  state per monitor over the matching rule; a reload after a protocol apply was
  not checked.
- A rule with `position = "auto"` is placed again when another monitor changes,
  so dsplr sends every position.
- A `monitors.lua` that is required and missing makes the whole config fail to
  load (0.57.1).
- Read in v0.57.1's source, not observed: Hyprland reloads when a required file
  changes, unless `disable_autoreload` is set, so a save likely reloads the
  config and drops every `eval` rule. The file holds the state on screen.

## Declined

- **A writer for the legacy hyprlang `monitors.conf`** (the owner's call,
  2026-11-09): Hyprland 0.57.1 reads no hyprlang config, so it would serve only
  0.56 and older. `dsplr save` there is `Unsupported`.
