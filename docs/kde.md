# KDE Plasma

The `kde` backend speaks KWin's own protocols; `crates/dsplr-backend/build.rs`
says which and where they come from. These facts are KWin 6.8.2's, read in its
source. Their XML holds CDATA, which `crcbl-wl-scanner` refuses, so `build.rs`
rewrites it; teaching the scanner CDATA is crcbl's call.

## What KWin does

- Before applying, it refuses an enabled output at a negative position, a
  position past 1,000,000, a mirror of itself, and turning off an output that
  lacks the `disable` capability. It does not check the "no gaps or overlaps"
  its protocol describes; dsplr's validation refuses gaps on KDE.
- It ignores an overscan above 100 and a VRR policy or RGB range it does not
  define, and accepts `set_primary_output` but ignores it, so dsplr sets the
  order with `set_priority`.
- It saves every configuration it applies to `kwinoutputconfig.json`, so only
  dsplr's revert undoes a change that is not kept.
- It reports no description, so a kanshi criterion matched by description, for a
  monitor without a serial, may match nothing.
