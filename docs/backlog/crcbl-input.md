# Take `crcbl-input` for the panel's keys, or keep the hand mapping

2026-11-10

`dsplr-gui`'s `keys::nav` maps Enter, Escape, the arrows and Tab by hand, where
crcbl's docs pair `TextPump` with `crcbl-input`'s action map. It would be a new
dependency, so it is the owner's call.

- (a) Keep the hand mapping (built).
- (b) Add `crcbl-input`.

Recommendation (not an answer): (a), since a handful of fixed keys does not
justify a dependency.
