# CLI paths without a test

2026-11-09

- `dsplr apply` when the desktop drops the test or apply because the displays
  changed (`Error::is_stale`), or cannot be reached (timeout, lost connection).
  Provoking `cancelled` through the CLI means winning a race; a transport
  failure needs a stalling compositor.
- `--backend` on the GUI, `watch` and `identify`. Its non-Linux arm is checked
  only by `cargo clippy -p dsplr-backend --target x86_64-pc-windows-gnu`.
- The kanshi parser was checked against kanshi's and libscfg's source, not a
  running kanshi.
