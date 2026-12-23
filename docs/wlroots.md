# wlroots compositors

The `wlr` backend drives `zwlr_output_manager_v1`. Sway and niri are also told
apart, by their IPC sockets, to save in their own config formats; other
compositors save through dsplr's profile store. The module docs of
`dsplr-persist`'s `sway` and `niri` say how each reads an output's settings.

## What niri does

The niri facts, here and in the code, were seen on niri 26.04. CI installs
whatever Arch ships, and the harness prints `niri --version`, so a failure after
an update shows which niri it was.

niri's `test` checks only that the serial is current and that some output stays
on (v26.04, `src/protocols/output_management.rs`): a nested niri passed a
99999x99999 custom mode. A layout niri cannot take is caught by the apply and
the read-back.

## What sway does

A reload clears a setting from an earlier command for the same connected output:
after a `scale` by identifier, then one by name, and a reload, a newly created
headless output with that identifier came up at scale 1 (sway 1.12).

## Declined

- **One connection per backend, so that the snapshot's serial guards the apply**
  (2026-11-10). Each request has a connection of its own. Every apply already
  starts from a snapshot read just before it, so a held connection would guard
  the same window, and would add a reconnect path.
