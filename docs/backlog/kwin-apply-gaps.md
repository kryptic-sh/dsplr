# What a KDE apply leaves behind or misreports

2026-11-10

- A custom mode of a change that was applied and then reverted stays in KWin's
  list: only a failed apply takes its new mode out again. Reduced blanking is
  off for a new mode, and CVT timings are not offered.
- An output added or removed while a configuration is made fails it with a
  translated message, so dsplr reports a refusal, not stale state.
- That KWin saves the change is said only once it is applied, on the bar's
  confirm line, and the CLI's prompt does not say it. It was designed to be said
  before the apply.
