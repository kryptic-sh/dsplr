# KWin output fields dsplr does not read

2026-11-10

EDID, EISA id, HDR, wide colour gamut, ICC profile, brightness, bits per colour
and the rest. The make is taken as KWin gives it (`kde/devices.rs`), which may
be a company name or a code; the EISA id is the PNP code, ready to go through
`PnpNames::make` if KWin reports codes.
