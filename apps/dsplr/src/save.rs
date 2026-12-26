//! `dsplr save`: the displays as they are now, saved where the desktop reads
//! them when it starts.

use std::io::{
    self,
    BufRead,
    IsTerminal,
};

use dsplr_backend::{
    Backend,
    Error,
    Persisted,
};
use dsplr_persist::diff::line_diff;
use dsplr_persist::login::{
    self,
    Login,
    Wm,
};
use dsplr_persist::managed::{
    Conflict,
    Ownership,
    Saved,
};

use crate::Exit;
use crate::apply::is_yes;

/// How `dsplr save` was asked to run.
pub struct Options {
    /// Overwrite whatever is there: a file edited by hand, or one with
    /// settings dsplr cannot carry over.
    pub force: bool,
    /// Replace a file someone else wrote without asking.
    pub yes: bool,
}

/// Saves the current state of `backend`'s displays.
pub async fn run(backend: &Backend, options: &Options) -> Exit {
    let layout = match crate::snapshot(backend).await {
        Ok(layout) => layout,
        Err(exit) => return exit,
    };
    let conflict = match backend.persist(&layout, None).await {
        Ok(persisted) => return saved(&persisted),
        Err(Error::Conflict(conflict)) => conflict,
        Err(error) => return failed(backend, &error),
    };
    if !allowed(&conflict, options) {
        return Exit::Failure;
    }
    match backend.persist(&layout, Some(&conflict.existing)).await {
        Ok(persisted) => saved(&persisted),
        Err(Error::Conflict(changed)) => {
            eprintln!(
                "dsplr: {} changed after it was shown, so nothing was saved; run dsplr save again",
                changed.path.display()
            );
            Exit::Failure
        }
        Err(error) => failed(backend, &error),
    }
}

fn failed(backend: &Backend, error: &Error) -> Exit {
    eprintln!("dsplr: cannot save on {}: {error}", backend.name());
    if matches!(error, Error::Unsupported { .. }) {
        // dsplr declined before writing anything, as validation does.
        Exit::Refused
    } else {
        Exit::Failure
    }
}

/// Why saving over the file of `conflict` is asked first, one message
/// each: a file dsplr cannot keep, or edited by hand, or someone else's, and
/// the settings of the main config it would stop applying.
pub fn conflict_notes(conflict: &Conflict) -> Vec<String> {
    let path = conflict.path.display();
    let mut notes = Vec::new();
    match (&conflict.unreadable, conflict.ownership) {
        (Some(reason), _) => notes.push(format!(
            "{path} holds what dsplr cannot keep, so saving would lose it: {reason}"
        )),
        (None, Ownership::EditedByHand) => {
            notes.push(format!("{path} was edited by hand since dsplr wrote it"));
        }
        (None, Ownership::Foreign) => {
            // nwg-displays writes a monitors.lua too; another tool's file
            // elsewhere (an autostart entry) is not said to be its.
            let whose = if conflict.path.ends_with("monitors.lua") {
                " (nwg-displays writes one too)"
            } else {
                ""
            };
            notes.push(format!(
                "{path} was not written by dsplr{whose}; dsplr replaces it with its own"
            ));
        }
        (None, Ownership::Managed | Ownership::Absent) => {}
    }
    if !conflict.shadowed.is_empty() {
        let mut note = format!(
            "once {path} is written, these settings of your config stop applying, since its node for the same output comes first and wins whole:"
        );
        for each in &conflict.shadowed {
            note.push_str("\n  ");
            note.push_str(&each.to_string());
        }
        notes.push(note);
    }
    notes
}

/// Shows what saving would change in the file of `conflict`, and whether
/// the user allows it: `--force`, or for a readable file someone else
/// wrote, or one whose writing would stop settings of the main config
/// applying, `--yes` or a yes on the terminal.
fn allowed(conflict: &Conflict, options: &Options) -> bool {
    for note in conflict_notes(conflict) {
        eprintln!("dsplr: {note}");
    }
    eprintln!("This is what saving changes in it:");
    eprint!("{}", line_diff(&conflict.existing, &conflict.new));
    if options.force {
        return true;
    }
    if conflict.needs_force() {
        eprintln!("dsplr: nothing was saved; --force replaces the file");
        return false;
    }
    replace_allowed(&conflict.path.display().to_string(), options.yes)
}

/// Whether the user allows replacing `what`: `yes` (`--yes`), or a yes on
/// the terminal. Without either, says why nothing was saved.
pub fn replace_allowed(what: &str, yes: bool) -> bool {
    if yes {
        return true;
    }
    if !io::stdin().is_terminal() {
        eprintln!(
            "dsplr: there is no terminal to ask on, so nothing was saved; pass --yes to replace it"
        );
        return false;
    }
    if ask(&format!("Replace {what}? [y/N] ")) {
        true
    } else {
        eprintln!("dsplr: nothing was saved");
        false
    }
}

/// Asks `question` on the terminal and waits for a line. Anything but yes,
/// and a terminal that closes, is no.
fn ask(question: &str) -> bool {
    eprint!("{question}");
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(_) => is_yes(&line),
        Err(error) => {
            eprintln!("dsplr: cannot read the answer: {error}");
            false
        }
    }
}

/// Says where the layout went, and what is left for the user to do.
fn saved(persisted: &Persisted) -> Exit {
    for message in saved_messages(persisted) {
        eprintln!("dsplr: {message}");
    }
    Exit::Success
}

/// Where the layout went, and what is left for the user to do, one message
/// each.
pub fn saved_messages(persisted: &Persisted) -> Vec<String> {
    let saved = match persisted {
        Persisted::File(saved) => saved,
        Persisted::ByDesktop { by } => return vec![format!("already saved, by {by}")],
        Persisted::WhenKept { by } => return vec![format!("handed to {by}")],
        Persisted::Profile(saved) => return profile_messages(saved),
    };
    let mut messages = vec![format!("saved to {}", saved.path.display())];
    messages.extend(
        saved
            .kept
            .iter()
            .map(|id| format!("kept the settings for {id}, which is not connected now")),
    );
    messages.extend(saved.kept_catch_all.map(|what| format!("kept {what}")));
    messages.extend(include_note(saved));
    messages
}

/// Where an X11 save went: the profile, and how it is put back at login.
fn profile_messages(saved: &login::Saved) -> Vec<String> {
    let name = &saved.name;
    let mut messages: Vec<String> = saved
        .taken
        .iter()
        .map(|taken| {
            format!(
                "the profile named \"{taken}\" is another one (saved by name, or for other outputs), so these outputs are saved under another name"
            )
        })
        .collect();
    messages.extend([
        format!("saved profile \"{name}\" to {}", saved.profile.display()),
        format!(
            "`dsplr restore` picks it while these outputs are connected, and `dsplr restore \"{name}\"` applies it"
        ),
    ]);
    match saved.login {
        Login::Autostart {
            ref path,
            created,
            unknown_desktop,
        } => {
            messages.push(if created {
                format!(
                    "wrote {}, so the session runs `dsplr restore --login` at login and puts it back",
                    path.display()
                )
            } else {
                format!(
                    "{} runs `dsplr restore --login` at login and puts it back",
                    path.display()
                )
            });
            if unknown_desktop {
                messages.push(format!(
                    "a window manager that runs no XDG autostart entries runs it from its own startup instead: `{}` in {}, `{}` in {}",
                    Wm::I3.line(),
                    Wm::I3.config(),
                    Wm::Bspwm.line(),
                    Wm::Bspwm.config()
                ));
            }
        }
        Login::Line(wm) => messages.push(format!(
            "{} runs no XDG autostart entries, so to put it back at login add this line to {} (dsplr never edits it):\n  {}",
            wm.name(),
            wm.config(),
            wm.line()
        )),
        Login::Desktop(desktop) => messages.push(format!(
            "{desktop} puts its own saved display layout back at login, so dsplr set nothing up to restore this profile then; `dsplr restore` applies it when run"
        )),
    }
    messages
}

/// What to tell the user about the line their main config needs, and about
/// the config's own rules that win over the saved file. The line goes where
/// the file's rules win: after the config's own on Hyprland, which uses the
/// last rule for a monitor, and on sway, which uses the last setting on a
/// reload; before them on niri, which uses the first output node naming an
/// output ([`Saved::first_wins`]). A rule on the other side wins
/// ([`Saved::overridden`]). sway also lets a rule naming an output by its
/// identifier win at startup over one naming it by connector, wherever each
/// is, so moving the line does not help with those
/// ([`Saved::beaten_at_startup`]).
fn include_note(saved: &Saved) -> Vec<String> {
    let (main, line, rules) = (saved.main_config.display(), saved.include_line, saved.rules);
    let (side, past) = if saved.first_wins {
        ("before", "above")
    } else {
        ("after", "below")
    };
    let include = if !saved.included {
        format!(
            "{main} does not seem to load it: add this line to it, {side} any {rules} there (dsplr never edits it):\n  {line}"
        )
    } else if saved.overridden {
        let (where_, wins) = if saved.first_wins {
            ("before", "win over")
        } else {
            ("after", "override")
        };
        format!(
            "{main} has {rules} {where_} {line}, and they {wins} the saved file; move {line} {past} them"
        )
    } else if saved.created {
        format!("{main} already has {line}")
    } else {
        String::new()
    };
    let beaten = if saved.beaten_at_startup.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = saved
            .beaten_at_startup
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect();
        format!(
            "{main} sets {} by sway's identifier, and when sway starts that wins over the saved file, which names the output by its connector, wherever {line} goes; remove those output commands, or name the output by its connector there",
            names.join(", ")
        )
    };
    [include, beaten]
        .into_iter()
        .filter(|message| !message.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use dsplr_persist::managed::Saved;

    /// The note as the CLI prints it.
    fn include_note(saved: &Saved) -> String {
        super::include_note(saved)
            .iter()
            .map(|message| format!("dsplr: {message}\n"))
            .collect()
    }

    fn saved(created: bool, included: bool) -> Saved {
        Saved {
            overridden: false,
            beaten_at_startup: Vec::new(),
            path: PathBuf::from("/h/.config/hypr/monitors.lua"),
            created,
            main_config: PathBuf::from("/h/.config/hypr/hyprland.lua"),
            include_line: r#"require("monitors")"#,
            rules: "hl.monitor calls",
            first_wins: false,
            included,
            kept: Vec::new(),
            kept_catch_all: None,
        }
    }

    #[test]
    fn a_kept_catch_all_is_said_after_the_kept_outputs() {
        let saved = Saved {
            kept: vec![dsplr_model::OutputId::Connector("DP-9".into())],
            kept_catch_all: Some("its catch-all rule"),
            ..saved(false, true)
        };
        let messages = super::saved_messages(&dsplr_backend::Persisted::File(saved));
        assert_eq!(
            messages[1..3],
            [
                "kept the settings for DP-9, which is not connected now",
                "kept its catch-all rule"
            ]
        );
    }

    fn x11(login: dsplr_persist::login::Login) -> Vec<String> {
        super::saved_messages(&dsplr_backend::Persisted::Profile(
            dsplr_persist::login::Saved {
                name: "eDP-1".parse().unwrap(),
                profile: PathBuf::from("/h/.config/dsplr/profiles/eDP-1.json"),
                login,
                taken: None,
            },
        ))
    }

    #[test]
    fn an_x11_save_names_the_profile_and_how_it_comes_back_at_login() {
        use dsplr_persist::login::{
            Login,
            Wm,
        };

        let entry = PathBuf::from("/h/.config/autostart/dsplr-restore.desktop");
        let written = x11(Login::Autostart {
            path: entry.clone(),
            created: true,
            unknown_desktop: false,
        });
        assert_eq!(
            written,
            [
                "saved profile \"eDP-1\" to /h/.config/dsplr/profiles/eDP-1.json",
                "`dsplr restore` picks it while these outputs are connected, and `dsplr restore \"eDP-1\"` applies it",
                "wrote /h/.config/autostart/dsplr-restore.desktop, so the session runs `dsplr restore --login` at login and puts it back",
            ]
        );
        let unknown = x11(Login::Autostart {
            path: entry,
            created: false,
            unknown_desktop: true,
        });
        assert_eq!(
            unknown[2],
            "/h/.config/autostart/dsplr-restore.desktop runs `dsplr restore --login` at login and puts it back"
        );
        assert!(
            unknown[3]
                .contains("`exec --no-startup-id dsplr restore --login --yes` in i3's config")
                && unknown[3].contains("`dsplr restore --login --yes &` in bspwmrc"),
            "{unknown:?}"
        );
        let i3 = x11(Login::Line(Wm::I3));
        assert_eq!(
            i3[2],
            "i3 runs no XDG autostart entries, so to put it back at login add this line to i3's config (~/.config/i3/config) (dsplr never edits it):\n  exec --no-startup-id dsplr restore --login --yes"
        );
        assert_eq!(i3.len(), 3);
        let xfce = x11(Login::Desktop("XFCE"));
        assert_eq!(
            xfce[2],
            "XFCE puts its own saved display layout back at login, so dsplr set nothing up to restore this profile then; `dsplr restore` applies it when run"
        );
    }

    #[test]
    fn only_a_monitors_lua_is_said_to_be_perhaps_nwg_displays() {
        use dsplr_persist::managed::{
            Conflict,
            Ownership,
        };

        let note = |path: &str| {
            super::conflict_notes(&Conflict {
                path: PathBuf::from(path),
                ownership: Ownership::Foreign,
                unreadable: None,
                existing: String::new(),
                new: String::new(),
                shadowed: Vec::new(),
            })
        };
        assert_eq!(
            note("/h/.config/hypr/monitors.lua"),
            [
                "/h/.config/hypr/monitors.lua was not written by dsplr (nwg-displays writes one too); dsplr replaces it with its own"
            ]
        );
        assert_eq!(
            note("/h/.config/autostart/dsplr-restore.desktop"),
            [
                "/h/.config/autostart/dsplr-restore.desktop was not written by dsplr; dsplr replaces it with its own"
            ]
        );
    }

    #[test]
    fn a_layout_the_desktop_saved_says_so_and_names_no_file() {
        let messages = super::saved_messages(&dsplr_backend::Persisted::ByDesktop {
            by: "KWin, in its kwinoutputconfig.json, when it applied it",
        });
        assert_eq!(
            messages,
            ["already saved, by KWin, in its kwinoutputconfig.json, when it applied it"]
        );
    }

    #[test]
    fn a_layout_the_desktop_saves_once_kept_says_so() {
        let messages = super::saved_messages(&dsplr_backend::Persisted::WhenKept {
            by: "Mutter, which writes monitors.xml once it is kept",
        });
        assert_eq!(
            messages,
            ["handed to Mutter, which writes monitors.xml once it is kept"]
        );
    }

    #[test]
    fn the_include_line_is_named_until_the_config_has_it() {
        for created in [true, false] {
            let note = include_note(&saved(created, false));
            assert!(
                note.contains("/h/.config/hypr/hyprland.lua")
                    && note.contains("after any hl.monitor calls")
                    && note.contains("\n  require(\"monitors\")\n"),
                "{note}"
            );
        }
        for created in [true, false] {
            let note = include_note(&Saved {
                overridden: true,
                ..saved(created, true)
            });
            assert!(note.contains("override the saved file"), "{note}");
        }
        assert_eq!(
            include_note(&saved(true, true)),
            "dsplr: /h/.config/hypr/hyprland.lua already has require(\"monitors\")\n"
        );
        assert_eq!(include_note(&saved(false, true)), "");
    }

    #[test]
    fn the_note_names_the_desktop_s_own_rules() {
        let sway = Saved {
            main_config: PathBuf::from("/h/.config/sway/config"),
            include_line: "include outputs",
            rules: "output commands",
            ..saved(true, false)
        };
        assert!(
            include_note(&sway).contains(
                "add this line to it, after any output commands there (dsplr never edits it):\n  include outputs\n"
            ),
            "{}",
            include_note(&sway)
        );
        let note = include_note(&Saved {
            included: true,
            overridden: true,
            ..sway
        });
        assert!(
            note.contains("has output commands after include outputs"),
            "{note}"
        );
        assert!(!note.contains("identifier"), "{note}");
    }

    /// niri uses the first output node naming an output, so the include
    /// goes before the config's own, and one of those before it wins.
    #[test]
    fn where_the_first_rule_wins_the_include_goes_before_the_rules() {
        let niri = Saved {
            main_config: PathBuf::from("/h/.config/niri/config.kdl"),
            include_line: r#"include "outputs.kdl""#,
            rules: "output nodes",
            first_wins: true,
            ..saved(true, false)
        };
        let note = include_note(&niri);
        assert!(
            note.contains(
                "add this line to it, before any output nodes there (dsplr never edits it):\n  include \"outputs.kdl\"\n"
            ),
            "{note}"
        );
        let note = include_note(&Saved {
            included: true,
            overridden: true,
            ..niri
        });
        assert_eq!(
            note,
            "dsplr: /h/.config/niri/config.kdl has output nodes before include \"outputs.kdl\", and they win over the saved file; move include \"outputs.kdl\" above them\n"
        );
    }

    /// An identifier rule before the include is not fixed by moving the
    /// include, so the note says what does, whether or not the config loads
    /// the file yet.
    #[test]
    fn identifier_rules_that_win_at_startup_get_their_own_fix() {
        let beaten = vec!["BOE 0x0AFC Unknown".to_owned()];
        for included in [true, false] {
            let note = include_note(&Saved {
                main_config: PathBuf::from("/h/.config/sway/config"),
                include_line: "include outputs",
                rules: "output commands",
                beaten_at_startup: beaten.clone(),
                ..saved(false, included)
            });
            assert!(
                note.contains(
                    "/h/.config/sway/config sets \"BOE 0x0AFC Unknown\" by sway's identifier"
                ) && note.contains(
                    "remove those output commands, or name the output by its connector there"
                ),
                "{note}"
            );
            assert!(!note.contains("move include outputs below"), "{note}");
            assert_eq!(note.contains("add this line"), !included, "{note}");
        }
    }
}
