# `dsplr set` cannot set primary, overscan or RGB range

2026-11-10

The GUI's panel edits the primary output, overscan and RGB range where the
backend has them (`Capabilities`); `dsplr set` has no flag for any of them.
