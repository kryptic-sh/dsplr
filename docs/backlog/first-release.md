# Cut v0.1.0 and set up its channels

2026-11-04

Nothing is tagged. The release jobs are in `ci.yml`; `publish-crates`,
`github-release` and `aur-bin` have never run. The owner cuts the tag when the
MVP is good enough. Still to do:

- Register the `dsplr-bin` AUR package for `aur-bin`.
- On the first tag, check that every channel published.
- Add the `dsplr` project entry to kryptic.sh (`kryptic-sh.github.io` has none).

Until the release exists `rehearse-release` skips its `aur-bin` dry run, so that
channel's first run against a version is the real one.

- (a) Tag once [the red e2e desktops](e2e-desktops-red.md) are green and the
  [hardware checks](manual-hardware-checks.md) chosen to come before v0.1.0 are
  done.
- (b) Tag before any hardware check, and fix what users find.

Recommendation (not an answer): (a), with Hyprland's checks and the switch as
recommended there, since a published version cannot be taken back, and `CI` is
red on `main` today.
