# Round logical sizes as each desktop does

2026-11-04

`OutputState::logical_size` rounds a fractional size (2560 at scale 1.75) to the
nearest pixel for every backend. Each desktop rounds its own way: record each,
with a test against a recorded reply.
