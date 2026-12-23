# Only `dsplr watch` waits for a change in flight

2026-11-10

The watch holds back while the revert point says a change waits to be kept.
Nothing else does:

- A `dsplr apply` started during a watch's restore replaces the watch's revert
  point, and the watch's keep then reports the change replaced.
- `dsplr save` never reads the revert point, so run while another change waits
  for its confirm it writes a layout nobody has confirmed. A revert then goes
  back at runtime only, and the file keeps that layout until it is saved again.

A lock that every flow takes, saving included, would cover both.
