# Backlog

Open work only, one line per item: its title, linked to its file in this
directory, and its issue number if it has one. The commit that closes an item
deletes its file and its line.

## Waiting on the owner

- [Publish secrets in the `release` environment](release-secrets.md)
- [Cut v0.1.0 and set up its channels](first-release.md)
- [The milestones' checks on real desktops](manual-hardware-checks.md)
- [Accept or fix what a save loses or misreads](what-a-save-loses.md)
- [Confirm the choices made for `dsplr save`](save-choices.md)
- [Confirm the choices made for saving on X11](x11-save-choices.md)
- [Confirm the choices made for profiles](profile-choices.md)
- [Confirm the choices made for `dsplr watch`](watch-choices.md)
- [Keep or drop kanshi's unset settings in imported profiles](kanshi-import-unset-settings.md)
- [Whether the fallback rule belongs in `Layout`](fallback-rule.md)
- [`--backend` on a Hyprland session, and aliases](backend-flag-choices.md)
- [The Hyprland watch misses monitor rules changed by others](hyprland-change-stream.md)
- [`dsplr watch` fights desktops that restore on X11](watch-on-x11-desktops.md)
- [X11 reads do not probe for new monitors](x11-probing.md)
- [autorandr profiles named by connector keep X's names](autorandr-connector-names.md)
- [A snapshot has no place for read-only facts](read-only-facts.md)
- [Confirm the GUI's and the confirm's defaults](gui-defaults.md)
- [Take `crcbl-input` for the panel's keys, or keep the hand mapping](crcbl-input.md)
- [Hyprland workspace rules](hyprland-workspace-rules.md)
- [Answer the refactor plan's decisions](refactor-plan-decisions.md)

## Next

- [Three e2e desktops fail on `main`: `hyprland`, `x11`, `xorg`](e2e-desktops-red.md)

## Checks still to make

- [CLI paths without a test](checks-cli-paths.md)
- [GUI paths not run or not looked at](checks-gui.md)
- [Hyprland behaviour not observed](checks-hyprland.md)
- [KDE and GNOME behaviour not observed](checks-kde-and-gnome.md)
- [wlroots compositors not run, or only headless](checks-wlroots.md)
- [X11 behaviour not tested](checks-x11.md)

## CI and release

- [Add a Miri job for the `wlr` dispatcher's decoding](miri-ci-job.md)
- [Broken rustdoc links, and no doc job in CI](rustdoc-links-and-doc-job.md)
- [Test failures not explained](unexplained-test-failures.md)

## Desktops, CLI and GUI

- [The confirm dialog misses the keyboard after a hotplug](confirm-dialog-focus-after-hotplug.md)
- [Adaptive sync on GNOME](gnome-adaptive-sync.md)
- [What a KDE apply leaves behind or misreports](kwin-apply-gaps.md)
- [KWin without the output device registry](kwin-device-globals.md)
- [KWin output fields dsplr does not read](kwin-unread-output-fields.md)
- [Round logical sizes as each desktop does](logical-size-rounding.md)
- [niri's save does not say how to stop being asked](niri-save-advice.md)
- [Saved and reported niri scales](niri-scale-precision.md)
- [Only `dsplr watch` waits for a change in flight](one-change-at-a-time.md)
- [Settings designed and not built](planned-settings-not-built.md)
- [`dsplr set` cannot set primary, overscan or RGB range](set-output-flags.md)
- [`dsplr watch` gives up after a Hyprland restart](watch-after-hyprland-restart.md)
