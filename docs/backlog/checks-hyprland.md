# Hyprland behaviour not observed

2026-11-04

- A monitor that can do HDR or 10 bits: the colour preset and bit depth were
  seen on a headless output only.
- A mirror being placed on its source by Hyprland (read in v0.57.1's source).
- That naming rules by connector in `eval` avoids `desc:`'s prefix match (`SER1`
  catching `SER12`): inferred, not seen.
- `dsplr restore` with a profile on a real Hyprland.
- `--backend` with any value on a Hyprland session.
