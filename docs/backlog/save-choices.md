# Confirm the choices made for `dsplr save`

2026-11-09

Each is built as said first; confirm or change.

Every desktop:

- `--force` replaces another tool's file without asking, `--yes` only a readable
  one. Or `--force` asks too. Keep: the flag is itself the say-so, the diff is
  still printed, and asking would make a script pass `--yes` as well.
- Exit `3` when the backend cannot save at all; `1` when a file needs `--force`,
  the user said no, there was no terminal, or a file failed. No config of the
  user's own exits `1`. Or `3`, as a save the backend cannot do there. Keep: `3`
  stays what dsplr declines as validation does, and `1` what a flag, an answer
  or a config file of the user's lets the next run do.
- A symbolic link at a saved file is refused, even with `--force`: the atomic
  rename would replace the link. Or write through to its target, a deployed copy
  or a checkout the user did not ask dsplr to edit. Keep: a refusal changes
  nothing and names the target.

Hyprland:

- A save carries over from the old `monitors.lua` what the snapshot lacks: the
  catch-all, rules for monitors not connected, a connected one's `vrr`, and its
  `bitdepth` and `cm` only where the snapshot has none (output off, unknown
  format). Or write only what is on screen, so a rule for a monitor gone for
  good does not stay until the file is edited (which then takes `--force`).
  Keep: a dropped rule is lost until its monitor is set up again, a stale one
  costs one edit.

sway (and, for the proxy, niri):

- `outputs` goes beside the config sway reads, so the line is `include outputs`;
  with `~/.sway/config` or `~/.i3/config` it lands there. Or always
  `$XDG_CONFIG_HOME/sway/`, which needs an absolute include (sway 1.12 did not
  load a quoted one with a space). Keep: the relative line has no path to quote.
- A monitor without a serial is named by connector. Or by `Make Model Unknown`,
  which beats a name command of the main config at startup (not on a reload) and
  moves the settings with the model, not the port. Keep: the identifier would
  override the main config's own command at startup and not on a reload.
- Old commands are carried only from a file in dsplr's form; anything else needs
  `--force`. Or carry unknown lines verbatim. Keep: a line dsplr cannot read may
  name a connected output and fight its new block.
- Behind a Wayland proxy (waypipe, a sandbox) the socket's process is the proxy,
  so saving is refused (not seen). Or trust `SWAYSOCK` or `NIRI_SOCKET` alone,
  which a nested compositor inherits. Keep: a refusal writes nothing, while the
  variable alone can write the outer compositor's config.

niri:

- A layout other than the one on screen is refused, since writing the file
  applies it. Or write it, skipping the test and the confirm. Keep: writing it
  would be an apply with nothing to revert it.
- Main config `output` nodes that the saved ones would hide make every save ask
  for a yes. Or require `--force`. Keep: nothing is deleted from the main
  config, and the ask names each setting that stops applying.
- `AdaptiveSync::Automatic` is written `on-demand=true`. Or refused, as on sway.
  Keep: it is niri's own on-demand setting, and refusing would stop a file that
  has it from being saved again.
- `wlr` claims `test_before_apply` on niri, whose test checks little. Or skip
  the step, as on Hyprland, losing the checks it does make until the apply.
  Keep: what niri does check is then caught before anything changes.

Recommendation (not an answer): confirm every one, each for the reason at its
"Keep".
