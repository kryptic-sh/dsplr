# Keep or drop kanshi's unset settings in imported profiles

2026-11-10

kanshi keeps an output's own value for whatever a profile leaves unset; a dsplr
profile holds every setting, so `dsplr profile import kanshi` takes those from
the output as it is at import time (defaults when it is not connected, and a
skipped profile when an enabled output then has no mode). It blocks nothing.

- (a) Keep it. No change to the model; a value re-set by hand later is restored
  to the old one.
- (b) Let a profile hold "unset" and "preferred" (an `Option` per setting),
  resolved at restore time as kanshi does. It follows kanshi exactly and imports
  profiles for outputs not connected, but changes `OutputState` and the JSON
  form that every backend and file format uses.

Recommendation (not an answer): (a), since (b) changes every backend and format
for the sake of an import.
