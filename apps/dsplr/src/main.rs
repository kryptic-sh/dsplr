//! The `dsplr` binary: display settings editor for Linux, a replacement for
//! nwg-displays.
//!
//! `dsplr list` and `dsplr backend` read the desktop; `dsplr apply` changes
//! it from a layout file and `dsplr set` one output at a time,
//! `dsplr restore --revert` goes back, `dsplr save` makes the current state
//! last, and `dsplr save --profile`, `dsplr restore` and `dsplr profile` keep
//! named layouts; `dsplr identify` names each monitor's output on it.
//! `dsplr` alone opens the GUI.

use std::fs;
use std::io::{
    self,
    Write,
};
use std::num::NonZeroU32;
use std::path::{
    Path,
    PathBuf,
};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Duration;

use clap::builder::{
    PossibleValuesParser,
    TypedValueParser,
};
use clap::{
    Args,
    CommandFactory,
    Parser,
    Subcommand,
};
use dsplr_backend::{
    Backend,
    Detection,
    Named,
    detect,
    detect_named,
};
use dsplr_config::Config;
use dsplr_model::Layout;
use dsplr_persist::profile::ProfileName;

mod apply;
mod backend;
mod gui;
mod identify;
mod list;
mod profile;
mod restore;
mod save;
mod set;
mod watch;

// `dsplr`'s command line. Its summary is the package `description` in
// `Cargo.toml` (`about` with no value), which `--help` and the man page follow
// with the paragraph in `long_about`.
#[derive(Debug, Parser)]
#[command(
    version,
    about,
    long_about = concat!(
        env!("CARGO_PKG_DESCRIPTION"),
        "\n\n",
        "Arrange, size and configure monitors on Hyprland, wlroots compositors, \
         KDE Plasma, GNOME and X11. Running `dsplr` without a subcommand opens \
         the GUI."
    )
)]
struct Cli {
    /// Use this backend instead of detecting one, for testing, or for a
    /// desktop offering more than one way to drive its displays. It must be
    /// reachable here: dsplr says what it found missing (exit 6) rather than
    /// use another.
    #[arg(long, global = true, value_name = "NAME", value_parser = backend_name())]
    backend: Option<Named>,
    /// Print shell completions for SHELL and exit.
    #[arg(long, value_name = "SHELL", exclusive = true)]
    completions: Option<CompletionShell>,
    /// Print the roff man page for dsplr and exit.
    #[arg(long, exclusive = true)]
    man: bool,
    /// Write the man pages of dsplr and its subcommands into DIR and exit.
    #[arg(long, value_name = "DIR", exclusive = true)]
    man_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

/// A shell for which `--completions` prints completion definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Elvish,
    Nushell,
}

impl CompletionShell {
    fn generate(self, out: &mut dyn Write) {
        let mut cmd = Cli::command();
        let bin = "dsplr";
        match self {
            Self::Bash => clap_complete::generate(clap_complete::Shell::Bash, &mut cmd, bin, out),
            Self::Zsh => clap_complete::generate(clap_complete::Shell::Zsh, &mut cmd, bin, out),
            Self::Fish => clap_complete::generate(clap_complete::Shell::Fish, &mut cmd, bin, out),
            Self::Powershell => {
                clap_complete::generate(clap_complete::Shell::PowerShell, &mut cmd, bin, out);
            }
            Self::Elvish => {
                clap_complete::generate(clap_complete::Shell::Elvish, &mut cmd, bin, out);
            }
            Self::Nushell => {
                clap_complete::generate(clap_complete_nushell::Nushell, &mut cmd, bin, out);
            }
        }
    }
}

impl Cli {
    /// Parses CLI arguments and rejects combining `--completions`, `--man` or
    /// `--man-dir` with a subcommand. `exclusive = true` already rejects
    /// combining them with other flags (such as `--backend` or each other),
    /// while allowing `--backend` before or after any subcommand.
    fn parse_from_args<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let cli = Self::try_parse_from(args)?;
        if cli.command.is_some() {
            let flag = if cli.completions.is_some() {
                Some("--completions <SHELL>")
            } else if cli.man {
                Some("--man")
            } else if cli.man_dir.is_some() {
                Some("--man-dir <DIR>")
            } else {
                None
            };
            if let Some(flag) = flag {
                return Err(Self::command().error(
                    clap::error::ErrorKind::ArgumentConflict,
                    format!("the argument '{flag}' cannot be used with a subcommand"),
                ));
            }
        }
        Ok(cli)
    }
}

/// Writes the roff man page `dsplr.1`, as [`write_man_dir`] writes it, to `out`.
fn render_man(out: &mut dyn Write) -> io::Result<()> {
    // No `help` subcommand, as in `generate_to`: it has no page to point at.
    clap_mangen::Man::new(Cli::command().disable_help_subcommand(true)).render(out)
}

/// Writes the man page of `dsplr` and of each of its subcommands into `dir`,
/// which must exist: `dsplr.1`, `dsplr-list.1`, `dsplr-profile-list.1` and so
/// on.
fn write_man_dir(dir: &Path) -> io::Result<()> {
    clap_mangen::generate_to(Cli::command(), dir)
}

/// `--backend`'s parser: one of [`Named::NAMES`], which clap lists when
/// another is given.
fn backend_name() -> impl TypedValueParser<Value = Named> {
    PossibleValuesParser::new(Named::NAMES)
        .try_map(|name| Named::from_name(&name).ok_or("not one of dsplr's backends"))
}

/// The backend `--backend` asked for, set once in [`main`] before any
/// command runs, so every place that finds a backend honours it: each
/// command, the GUI's backend thread, `dsplr watch` reconnecting, and the
/// revert watchdog, which is started with it.
static FORCED: OnceLock<Named> = OnceLock::new();

/// The backend `--backend` asked for, if it did.
fn forced() -> Option<Named> {
    FORCED.get().copied()
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Outputs, their modes and their current state.
    List {
        /// Print the layout as JSON, the form profiles use.
        #[arg(long)]
        json: bool,
    },
    /// Which backend was detected, what was checked, and its capabilities.
    Backend,
    /// Apply a whole layout from a JSON file, as `dsplr list --json` writes
    /// it, and ask whether to keep it.
    Apply {
        /// The layout file.
        file: PathBuf,
        #[command(flatten)]
        apply: ApplyArgs,
    },
    /// Change one output's settings, leaving the others as they are, and ask
    /// whether to keep the change, as `dsplr apply` does.
    Set {
        /// The output: its connector (`DP-1`), or its description as
        /// `dsplr list` prints it (make, model and serial). The start of a
        /// description is enough when it names one output.
        output: String,
        #[command(flatten)]
        changes: set::Changes,
        #[command(flatten)]
        apply: ApplyArgs,
    },
    /// Save the displays as they are now where the desktop reads them when
    /// it starts: on Hyprland, the monitors.lua beside its hyprland.lua; on
    /// sway, the outputs file beside its config; on niri, the outputs.kdl
    /// beside its config.kdl, which niri also reloads at once; on X11, as
    /// the profile for the outputs connected now in dsplr's own store, with
    /// an XDG autostart entry running `dsplr restore --login` at login (under
    /// i3 or bspwm, the line for their startup is shown instead; none where
    /// the desktop puts its own layout back). With
    /// --profile, as a named profile in dsplr's own store instead, on any
    /// desktop.
    Save {
        /// Overwrite the file even when it was edited by hand, or holds
        /// settings dsplr cannot keep (they are lost); replace a profile, or
        /// one that cannot be read, without asking.
        #[arg(long)]
        force: bool,
        /// Replace a file another tool wrote (nwg-displays'), or a profile of
        /// the same name, without asking.
        #[arg(long)]
        yes: bool,
        /// Save as the profile NAME in $XDG_CONFIG_HOME/dsplr/profiles:
        /// ASCII letters and digits, spaces, '-', '_' and '.', starting with a
        /// letter, a digit or '_', and not ending in a space or '.'.
        #[arg(long, value_name = "NAME")]
        profile: Option<ProfileName>,
    },
    /// Apply a saved profile: the one named, or else the one saved for
    /// exactly the outputs connected now, else the most recently saved one
    /// for some of them; with none, nothing changes (exit 7). With --revert,
    /// go back to the layout from before the last change instead.
    ///
    /// Run from a desktop's autostart, where there is no terminal to
    /// confirm on, it needs --yes to change the displays.
    Restore {
        /// The profile to apply.
        #[arg(value_name = "NAME", conflicts_with = "revert")]
        name: Option<ProfileName>,
        /// Apply the last revert point, without asking.
        #[arg(long, conflicts_with_all = ["yes", "dry_run", "confirm_timeout"])]
        revert: bool,
        /// Run at login, from the autostart entry `dsplr save` writes on
        /// X11: change nothing and exit 0, saying nothing, unless this is an
        /// X11 session whose desktop leaves the displays to dsplr (not KDE,
        /// Xfce, MATE, Cinnamon, LXQt, Budgie, Deepin or Unity, which put
        /// their own layout back).
        #[arg(long, conflicts_with_all = ["name", "revert"])]
        login: bool,
        /// Run as a change's watchdog: wait this many seconds first.
        #[arg(
            long,
            hide = true,
            value_name = "SECS",
            requires = "token",
            requires = "revert"
        )]
        after: Option<u64>,
        /// Run as a change's watchdog: revert only while the revert point
        /// holds this token.
        #[arg(long, hide = true, requires = "after")]
        token: Option<String>,
        #[command(flatten)]
        apply: ApplyArgs,
    },
    /// Stay running, and each time the set of connected outputs changes,
    /// apply the profile `dsplr restore` would pick for them, as
    /// `dsplr restore --yes` does: kept without asking, with the revert
    /// point written for `dsplr restore --revert`. The outputs connected
    /// when it starts count as a change. Other changes (a mode, a position,
    /// an output switched off) restore nothing. Stops on SIGINT or SIGTERM.
    Watch {
        /// Run on KDE Plasma and GNOME too, which restore their own saved
        /// layouts when outputs are plugged in.
        #[arg(long)]
        force: bool,
    },
    /// Show each output's name and description on its monitor for a few
    /// seconds, or until one is clicked. Needs a GUI session with panels
    /// (layer-shell on Wayland, as GNOME lacks): exits 3 where there are
    /// none, 1 where no window can be opened.
    Identify,
    /// List, show and remove the profiles `dsplr save --profile` saves, and
    /// import kanshi's or autorandr's.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
}

#[derive(Debug, Subcommand)]
enum ProfileCommand {
    /// Each profile's name, the outputs it is for, and when it was saved.
    List {
        /// Print them as JSON.
        #[arg(long)]
        json: bool,
    },
    /// A profile's layout, as `dsplr list` prints one.
    Show {
        name: ProfileName,
        /// Print it as JSON, the form `dsplr apply` reads.
        #[arg(long)]
        json: bool,
    },
    /// Remove a profile.
    Rm { name: ProfileName },
    /// Import another tool's profiles into the store. What the tool leaves
    /// to an output (a mode without a refresh, a setting not given) is
    /// taken from it as it is now when it is connected, so import with the
    /// outputs connected; each such choice is said. A profile dsplr cannot
    /// hold is skipped, with why.
    Import {
        /// The tool whose profiles to import.
        from: ImportFrom,
        /// Where its profiles are, the tool's own lookup when left out.
        /// kanshi: its config file (`$XDG_CONFIG_HOME/kanshi/config`, else
        /// `~/.config/kanshi/config`). autorandr: a directory of profiles,
        /// or one profile's (each of `$XDG_CONFIG_DIRS`, default `/etc/xdg`,
        /// with `/autorandr`; then `~/.autorandr`, else
        /// `$XDG_CONFIG_HOME/autorandr`).
        path: Option<PathBuf>,
        /// Replace a profile of the same name in the store.
        #[arg(long)]
        force: bool,
    },
}

/// A tool whose profiles `dsplr profile import` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum ImportFrom {
    Kanshi,
    Autorandr,
}

/// The flags of every command that changes the displays through the confirm
/// flow (`apply::run`).
#[derive(Debug, Args)]
struct ApplyArgs {
    /// Keep the change without asking. The revert point is still written,
    /// for `dsplr restore --revert`.
    #[arg(long)]
    yes: bool,
    /// Check the layout without applying it: validate it, then have the
    /// desktop test it where it has a real test.
    #[arg(long)]
    dry_run: bool,
    /// Seconds to wait for an answer before reverting, in place of the
    /// configured `confirm.timeout_secs`.
    #[arg(long, hide = true, value_name = "SECS")]
    confirm_timeout: Option<NonZeroU32>,
}

/// dsplr's exit codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exit {
    Success = 0,
    Failure = 1,
    /// A usage error: clap exits with this code for the ones it finds, and
    /// dsplr for the ones only the displays show, such as an output name
    /// that names no output.
    Usage = 2,
    /// dsplr refused before asking the desktop or writing anything:
    /// validation refused the layout, the backend cannot put it into the
    /// desktop's request, or the backend cannot save here at all.
    Refused = 3,
    /// The desktop refused the layout.
    BackendRefused = 4,
    /// The change was reverted: declined, or not confirmed in time.
    Reverted = 5,
    NoBackend = 6,
    /// `dsplr restore` without a name found no profile for the outputs
    /// connected now, and changed nothing.
    NoProfile = 7,
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit as u8)
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse_from_args(std::env::args_os()).unwrap_or_else(|error| error.exit());
    if let Some(shell) = cli.completions {
        let mut buf = Vec::new();
        shell.generate(&mut buf);
        return write_stdout(&buf).unwrap_or(Exit::Success).into();
    }
    if cli.man {
        let mut buf = Vec::new();
        if let Err(error) = render_man(&mut buf) {
            eprintln!("dsplr: {error}");
            return Exit::Failure.into();
        }
        return write_stdout(&buf).unwrap_or(Exit::Success).into();
    }
    if let Some(dir) = &cli.man_dir {
        if let Err(error) = write_man_dir(dir) {
            eprintln!(
                "dsplr: cannot write the man pages to {}: {error}",
                dir.display()
            );
            return Exit::Failure.into();
        }
        return Exit::Success.into();
    }
    if let Some(named) = cli.backend {
        FORCED.get_or_init(|| named);
    }
    let Some(command) = cli.command else {
        return gui::run().into();
    };
    match runtime() {
        Ok(runtime) => runtime.block_on(run(command)).into(),
        Err(exit) => exit.into(),
    }
}

/// The current-thread runtime every command and the GUI's backend thread
/// run on, or, when it cannot start, the error reported and the exit code.
fn runtime() -> Result<tokio::runtime::Runtime, Exit> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            eprintln!("dsplr: cannot start the async runtime: {error}");
            Exit::Failure
        })
}

async fn run(command: Command) -> Exit {
    match command {
        Command::Backend => {
            let detection = detection().await;
            let code = if detection.backend.is_some() {
                Exit::Success
            } else {
                Exit::NoBackend
            };
            print(&backend::describe(&detection).await).unwrap_or(code)
        }
        Command::List { json } => list(json).await,
        Command::Apply { file, apply } => apply_file(&file, &apply).await,
        Command::Set {
            output,
            changes,
            apply,
        } => set(&output, &changes, &apply).await,
        Command::Save {
            force,
            yes,
            profile,
        } => match find_backend().await {
            Ok(backend) => {
                let options = save::Options { force, yes };
                match profile {
                    Some(name) => profile::save(&backend, &name, &options).await,
                    None => save::run(&backend, &options).await,
                }
            }
            Err(exit) => exit,
        },
        Command::Restore {
            revert: true,
            after,
            token,
            ..
        } => restore::run(after.map(Duration::from_secs), token.as_deref()).await,
        Command::Restore {
            login: true, apply, ..
        } => match apply_options(&apply) {
            Ok(options) => profile::restore_at_login(&options).await,
            Err(exit) => exit,
        },
        Command::Restore { name, apply, .. } => match apply_options(&apply) {
            Ok(options) => profile::restore(name.as_ref(), &options).await,
            Err(exit) => exit,
        },
        Command::Watch { force } => match config() {
            Ok(config) => watch::run(force, config.confirm.timeout()).await,
            Err(exit) => exit,
        },
        Command::Identify => identify::run().await,
        Command::Profile { command } => match command {
            ProfileCommand::List { json } => profile::list(json),
            ProfileCommand::Show { name, json } => profile::show(&name, json),
            ProfileCommand::Rm { name } => profile::remove(&name),
            ProfileCommand::Import {
                from: ImportFrom::Kanshi,
                path,
                force,
            } => profile::import_kanshi(path, force).await,
            ProfileCommand::Import {
                from: ImportFrom::Autorandr,
                path,
                force,
            } => profile::import_autorandr(path, force).await,
        },
    }
}

/// Detection, or with `--backend` only the backend it names.
async fn detection() -> Detection {
    match forced() {
        Some(named) => detect_named(named).await,
        None => detect().await,
    }
}

/// The backend for this desktop, or the one `--backend` names; or, when
/// there is none, the checks that found none, reported, and the exit code.
async fn find_backend() -> Result<Backend, Exit> {
    let Detection { checks, backend } = detection().await;
    backend.ok_or_else(|| {
        match forced() {
            Some(named) => eprintln!("dsplr: the {} backend is not usable here", named.name()),
            None => eprintln!("dsplr: no backend for this desktop"),
        }
        eprint!("{}", backend::describe_checks(&checks));
        Exit::NoBackend
    })
}

async fn apply_file(file: &Path, args: &ApplyArgs) -> Exit {
    let layout = match fs::read_to_string(file)
        .map_err(|error| error.to_string())
        .and_then(|text| Layout::from_json(&text).map_err(|error| error.to_string()))
    {
        Ok(layout) => layout,
        Err(error) => {
            eprintln!("dsplr: {}: {error}", file.display());
            return Exit::Failure;
        }
    };
    let options = match apply_options(args) {
        Ok(options) => options,
        Err(exit) => return exit,
    };
    let backend = match find_backend().await {
        Ok(backend) => backend,
        Err(exit) => return exit,
    };
    apply::file(&backend, &layout, &options).await
}

async fn set(output: &str, changes: &set::Changes, args: &ApplyArgs) -> Exit {
    let options = match apply_options(args) {
        Ok(options) => options,
        Err(exit) => return exit,
    };
    let backend = match find_backend().await {
        Ok(backend) => backend,
        Err(exit) => return exit,
    };
    set::run(&backend, output, changes, &options).await
}

/// The confirm flow's options from its flags, the timeout from the config
/// unless `--confirm-timeout` gives one.
fn apply_options(args: &ApplyArgs) -> Result<apply::Options, Exit> {
    let confirm_timeout = match args.confirm_timeout {
        Some(secs) => Duration::from_secs(secs.get().into()),
        None => config()?.confirm.timeout(),
    };
    Ok(apply::Options {
        yes: args.yes,
        dry_run: args.dry_run,
        confirm_timeout,
    })
}

/// `config.toml`'s settings, or the defaults; when the config cannot be
/// read, the error reported and the exit code.
fn config() -> Result<Config, Exit> {
    match Config::load() {
        Ok((config, _)) => {
            for warning in &config.keys.warnings {
                eprintln!("dsplr: config.toml: {warning}");
            }
            Ok(config)
        }
        Err(error) => {
            eprintln!("dsplr: {error}");
            Err(Exit::Failure)
        }
    }
}

/// The displays' current state, or, when they cannot be read, the error
/// reported and the exit code.
async fn snapshot(backend: &Backend) -> Result<Layout, Exit> {
    backend.snapshot().await.map_err(|error| {
        eprintln!(
            "dsplr: cannot read the displays from {}: {error}",
            backend.name()
        );
        Exit::Failure
    })
}

async fn list(json: bool) -> Exit {
    let backend = match find_backend().await {
        Ok(backend) => backend,
        Err(exit) => return exit,
    };
    let layout = match snapshot(&backend).await {
        Ok(layout) => layout,
        Err(exit) => return exit,
    };
    let text = if json {
        match layout.to_json() {
            Ok(mut text) => {
                text.push('\n');
                text
            }
            Err(error) => {
                eprintln!("dsplr: cannot write the layout as JSON: {error}");
                return Exit::Failure;
            }
        }
    } else {
        list::describe(&layout)
    };
    print(&text).unwrap_or(Exit::Success)
}

/// Writes `text` to stdout. A broken pipe exits cleanly without noise, while
/// any other write error is reported to stderr and returned as the exit code,
/// rather than panicking as `print!` does.
fn print(text: &str) -> Option<Exit> {
    write_stdout(text.as_bytes())
}

/// Writes `bytes` to stdout. A broken pipe exits cleanly without noise, while
/// any other write error is reported to stderr and returned as the exit code,
/// rather than panicking as `print!` does.
fn write_stdout(bytes: &[u8]) -> Option<Exit> {
    let mut stdout = io::stdout().lock();
    write_to(&mut stdout, bytes)
}

fn write_to(writer: &mut impl Write, bytes: &[u8]) -> Option<Exit> {
    match writer.write_all(bytes).and_then(|()| writer.flush()) {
        Ok(()) => None,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => None,
        Err(error) => {
            eprintln!("dsplr: cannot write to stdout: {error}");
            Some(Exit::Failure)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::io::{
        self,
        Write,
    };
    use std::path::Path;
    use std::process::ExitCode;

    use clap::error::ErrorKind;
    use clap::{
        CommandFactory,
        Parser,
    };

    use dsplr_backend::Named;

    use super::{
        ApplyArgs,
        Cli,
        Command,
        CompletionShell,
        Exit,
        ImportFrom,
        ProfileCommand,
        render_man,
        write_man_dir,
        write_to,
    };

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn list_takes_a_json_flag() {
        let cli = Cli::try_parse_from(["dsplr", "list", "--json"]).unwrap();
        assert!(matches!(cli.command, Some(Command::List { json: true })));
        let cli = Cli::try_parse_from(["dsplr", "list"]).unwrap();
        assert!(matches!(cli.command, Some(Command::List { json: false })));
    }

    #[test]
    fn the_watchdog_needs_revert_and_both_its_arguments() {
        assert!(Cli::try_parse_from(["dsplr", "restore", "--revert", "--after", "25"]).is_err());
        assert!(Cli::try_parse_from(["dsplr", "restore", "--revert", "--token", "t"]).is_err());
        assert!(
            Cli::try_parse_from(["dsplr", "restore", "--after", "25", "--token", "t"]).is_err()
        );
        let cli = Cli::try_parse_from([
            "dsplr", "restore", "--revert", "--after", "25", "--token", "t",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Restore { after: Some(25), token: Some(ref t), .. }) if t == "t"
        ));
    }

    #[test]
    fn apply_takes_a_file_and_its_flags() {
        let cli = Cli::try_parse_from(["dsplr", "apply", "l.json", "--yes", "--dry-run"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Apply {
                apply: ApplyArgs {
                    yes: true,
                    dry_run: true,
                    confirm_timeout: None,
                },
                ..
            })
        ));
        assert!(
            Cli::try_parse_from(["dsplr", "apply", "l.json", "--confirm-timeout", "0"]).is_err(),
            "a zero timeout could never be confirmed"
        );
    }

    #[test]
    fn save_takes_force_yes_and_a_profile() {
        let cli = Cli::try_parse_from(["dsplr", "save"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Save {
                force: false,
                yes: false,
                profile: None,
            })
        ));
        let cli = Cli::try_parse_from(["dsplr", "save", "--force", "--yes"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Save {
                force: true,
                yes: true,
                profile: None,
            })
        ));
        let cli = Cli::try_parse_from(["dsplr", "save", "--profile", "laptop only"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Save { profile: Some(ref name), .. }) if name.as_str() == "laptop only"
        ));
    }

    /// The name becomes a file name, so one that could reach outside the
    /// store is a usage error before anything runs.
    #[test]
    fn a_profile_name_that_is_not_a_plain_file_name_is_a_usage_error() {
        for name in ["", "../x", "a/b", ".hidden", "a..b", "-x", "desk.", "Büro"] {
            for args in [
                &["dsplr", "save", "--profile", name][..],
                &["dsplr", "restore", name],
                &["dsplr", "profile", "show", name],
                &["dsplr", "profile", "rm", name],
            ] {
                let error = Cli::try_parse_from(args).unwrap_err();
                assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
            }
        }
    }

    #[test]
    fn restore_takes_a_name_or_revert_and_the_apply_flags() {
        let cli = Cli::try_parse_from(["dsplr", "restore"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Restore {
                name: None,
                revert: false,
                ..
            })
        ));
        let cli = Cli::try_parse_from(["dsplr", "restore", "desk", "--yes", "--dry-run"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Restore {
                name: Some(ref name),
                revert: false,
                apply: ApplyArgs { yes: true, dry_run: true, .. },
                ..
            }) if name.as_str() == "desk"
        ));
        // A revert goes back without asking, so the confirm flow's flags
        // mean nothing to it.
        for args in [
            &["dsplr", "restore", "desk", "--revert"][..],
            &["dsplr", "restore", "--revert", "--yes"],
            &["dsplr", "restore", "--revert", "--dry-run"],
            &["dsplr", "restore", "--revert", "--confirm-timeout", "5"],
        ] {
            let error = Cli::try_parse_from(args).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
        }
    }

    #[test]
    fn restore_at_login_takes_the_apply_flags_and_no_name() {
        let cli = Cli::try_parse_from(["dsplr", "restore", "--login", "--yes"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Restore {
                login: true,
                name: None,
                apply: ApplyArgs { yes: true, .. },
                ..
            })
        ));
        for args in [
            &["dsplr", "restore", "--login", "desk"][..],
            &["dsplr", "restore", "--login", "--revert"],
        ] {
            let error = Cli::try_parse_from(args).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
        }
    }

    #[test]
    fn watch_takes_force_only() {
        let cli = Cli::try_parse_from(["dsplr", "watch"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Watch { force: false })));
        let cli = Cli::try_parse_from(["dsplr", "watch", "--force"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Watch { force: true })));
        for flag in ["--yes", "--dry-run"] {
            let error = Cli::try_parse_from(["dsplr", "watch", flag]).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{flag}: {error}");
        }
    }

    #[test]
    fn profile_lists_shows_and_removes() {
        let cli = Cli::try_parse_from(["dsplr", "profile", "list", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::List { json: true }
            })
        ));
        let cli = Cli::try_parse_from(["dsplr", "profile", "show", "desk", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::Show { ref name, json: true }
            }) if name.as_str() == "desk"
        ));
        let cli = Cli::try_parse_from(["dsplr", "profile", "rm", "desk"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::Rm { ref name }
            }) if name.as_str() == "desk"
        ));
        assert!(Cli::try_parse_from(["dsplr", "profile"]).is_err());
        assert!(Cli::try_parse_from(["dsplr", "profile", "show"]).is_err());
        let cli = Cli::try_parse_from(["dsplr", "profile", "import", "kanshi"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::Import {
                    from: ImportFrom::Kanshi,
                    path: None,
                    force: false
                }
            })
        ));
        let cli = Cli::try_parse_from([
            "dsplr",
            "profile",
            "import",
            "kanshi",
            "/k/config",
            "--force",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::Import { ref path, force: true, .. }
            }) if path.as_deref() == Some(std::path::Path::new("/k/config"))
        ));
        let cli = Cli::try_parse_from(["dsplr", "profile", "import", "autorandr"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Profile {
                command: ProfileCommand::Import {
                    from: ImportFrom::Autorandr,
                    path: None,
                    force: false
                }
            })
        ));
        assert!(Cli::try_parse_from(["dsplr", "profile", "import", "xrandr"]).is_err());
    }

    #[test]
    fn dsplr_s_usage_code_is_clap_s() {
        let error = Cli::try_parse_from(["dsplr", "set", "DP-1", "--scale", "0"]).unwrap_err();
        assert_eq!(error.exit_code(), Exit::Usage as i32);
    }

    #[test]
    fn set_takes_an_output_its_changes_and_the_apply_flags() {
        let cli = Cli::try_parse_from([
            "dsplr",
            "set",
            "DP-1",
            "--pos",
            "-1920,0",
            "--disable",
            "--yes",
        ])
        .unwrap();
        let Some(Command::Set {
            output,
            changes,
            apply,
        }) = cli.command
        else {
            panic!("not set: {cli:?}");
        };
        assert_eq!(output, "DP-1");
        assert_eq!(changes.pos, Some((-1920, 0)));
        assert!(changes.disable && !changes.enable);
        assert!(apply.yes && !apply.dry_run);
    }

    #[test]
    fn set_needs_a_change_and_takes_one_of_enable_and_disable() {
        for args in [
            &["dsplr", "set", "DP-1"][..],
            &["dsplr", "set", "DP-1", "--yes", "--dry-run"],
            &["dsplr", "set", "DP-1", "--enable", "--disable"],
            &["dsplr", "set", "DP-1", "--mirror", "DP-2", "--no-mirror"],
            &["dsplr", "set", "--pos", "0,0"],
        ] {
            let error = Cli::try_parse_from(args).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
        }
        for change in [
            &["--mode", "1920x1080"][..],
            &["--pos", "0,0"],
            &["--scale", "1.5"],
            &["--transform", "flipped-90"],
            &["--vrr", "on"],
            &["--enable"],
            &["--disable"],
            &["--mirror", "DP-2"],
            &["--no-mirror"],
        ] {
            let args = [&["dsplr", "set", "DP-1"][..], change].concat();
            assert!(Cli::try_parse_from(&args).is_ok(), "{args:?}");
        }
    }

    #[test]
    fn set_refuses_values_its_parsers_refuse() {
        for (flag, value) in [
            ("--mode", "1920x1080@"),
            ("--pos", "0"),
            ("--scale", "-1"),
            ("--transform", "rotate-90"),
            ("--vrr", "yes"),
        ] {
            let error = Cli::try_parse_from(["dsplr", "set", "DP-1", flag, value]).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{flag} {value}");
        }
    }

    #[test]
    fn backend_takes_a_backend_s_name_before_or_after_the_command() {
        let cli = Cli::try_parse_from(["dsplr", "--backend", "wlr", "list"]).unwrap();
        assert_eq!(cli.backend, Some(Named::Wlr));
        let cli = Cli::try_parse_from(["dsplr", "list", "--backend", "gnome"]).unwrap();
        assert_eq!(cli.backend, Some(Named::Gnome));
        // The GUI's too.
        let cli = Cli::try_parse_from(["dsplr", "--backend", "kde"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.backend, Some(Named::Kde));
        let cli = Cli::try_parse_from(["dsplr", "--backend", "x11", "backend"]).unwrap();
        assert_eq!(cli.backend, Some(Named::Randr));
        assert_eq!(
            Cli::try_parse_from(["dsplr", "list"]).unwrap().backend,
            None
        );
        // The watchdog's command line, as `restore::spawn_watchdog` builds it.
        let cli = Cli::try_parse_from([
            "dsplr",
            "restore",
            "--revert",
            "--after",
            "25",
            "--token",
            "t",
            "--backend",
            "hyprland",
        ])
        .unwrap();
        assert_eq!(cli.backend, Some(Named::Hyprland));
    }

    #[test]
    fn an_unknown_backend_is_a_usage_error_listing_the_names() {
        for name in ["sway", "niri", "Wlr", ""] {
            let error = Cli::try_parse_from(["dsplr", "--backend", name, "list"]).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{name:?}");
            if !name.is_empty() {
                let text = error.to_string();
                for known in Named::NAMES {
                    assert!(text.contains(known), "{known} in {text}");
                }
            }
        }
    }

    #[test]
    fn identify_takes_no_arguments() {
        let cli = Cli::try_parse_from(["dsplr", "identify"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Identify)));
        for extra in ["DP-1", "--time", "--json"] {
            let error = Cli::try_parse_from(["dsplr", "identify", extra]).unwrap_err();
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{extra}");
        }
    }

    #[test]
    fn completions_generate_for_every_shell() {
        let shells = [
            CompletionShell::Bash,
            CompletionShell::Zsh,
            CompletionShell::Fish,
            CompletionShell::Powershell,
            CompletionShell::Elvish,
            CompletionShell::Nushell,
        ];
        for shell in shells {
            let mut buf = Vec::new();
            shell.generate(&mut buf);
            let script = String::from_utf8(buf).expect("completions must be valid UTF-8");
            assert!(!script.is_empty(), "{shell:?} produced empty completions");
            assert!(
                script.contains("dsplr"),
                "{shell:?} completions missing command name"
            );
            for subcommand in [
                "list", "backend", "set", "apply", "save", "restore", "profile", "watch",
                "identify",
            ] {
                assert!(
                    script.contains(subcommand),
                    "{shell:?} completions missing subcommand {subcommand}"
                );
            }
        }
    }

    #[test]
    fn man_page_renders_roff_with_subcommands_and_current_help() {
        let mut buf = Vec::new();
        render_man(&mut buf).expect("man page render should succeed");
        let roff = String::from_utf8(buf).expect("man page must be valid UTF-8");
        assert!(
            roff.contains(".TH dsplr"),
            "man page missing .TH dsplr header"
        );
        assert!(roff.contains("SYNOPSIS"), "man page missing SYNOPSIS");
        for subcommand in [
            "list", "backend", "set", "apply", "save", "restore", "profile", "watch", "identify",
        ] {
            assert!(
                roff.contains(subcommand),
                "man page missing subcommand {subcommand}"
            );
        }
        assert!(
            !roff.contains("does not apply yet"),
            "man page still contains stale randr help text"
        );
    }

    /// The pages `--man-dir` owes: one for `command`, named `name`, and one
    /// for each visible subcommand under it, named after the path to it.
    fn man_page_names(command: &clap::Command, name: &str, names: &mut BTreeSet<String>) {
        names.insert(format!("{name}.1"));
        for sub in command.get_subcommands().filter(|sub| !sub.is_hide_set()) {
            man_page_names(sub, &format!("{name}-{}", sub.get_name()), names);
        }
    }

    #[test]
    fn man_dir_writes_a_page_for_every_command_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        write_man_dir(dir.path()).unwrap();

        let mut expected = BTreeSet::new();
        man_page_names(&Cli::command(), "dsplr", &mut expected);
        assert!(
            expected.contains("dsplr-profile-import.1"),
            "got {expected:?}"
        );
        let written: BTreeSet<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(written, expected);

        for name in &written {
            let page = fs::read_to_string(dir.path().join(name)).unwrap();
            let title = name.strip_suffix(".1").unwrap();
            assert!(page.contains(&format!(".TH {title} 1")), "{name}: {page:?}");
        }

        // `--man` prints the same root page.
        let mut root = Vec::new();
        render_man(&mut root).unwrap();
        assert_eq!(
            String::from_utf8(root).unwrap(),
            fs::read_to_string(dir.path().join("dsplr.1")).unwrap()
        );
    }

    #[test]
    fn man_dir_fails_when_the_directory_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let error = write_man_dir(&missing).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound, "{error}");
        assert!(!missing.exists());
    }

    #[test]
    fn completions_and_man_parse_and_reject_combinations() {
        for (name, expected) in [
            ("bash", CompletionShell::Bash),
            ("zsh", CompletionShell::Zsh),
            ("fish", CompletionShell::Fish),
            ("powershell", CompletionShell::Powershell),
            ("elvish", CompletionShell::Elvish),
            ("nushell", CompletionShell::Nushell),
        ] {
            let cli = Cli::parse_from_args(["dsplr", "--completions", name]).unwrap();
            assert_eq!(cli.completions, Some(expected));
            assert!(!cli.man);
            assert!(cli.command.is_none());
        }

        let cli = Cli::parse_from_args(["dsplr", "--man"]).unwrap();
        assert!(cli.man);
        assert_eq!(cli.completions, None);
        assert!(cli.command.is_none());

        let cli = Cli::parse_from_args(["dsplr", "--man-dir", "d"]).unwrap();
        assert_eq!(cli.man_dir.as_deref(), Some(Path::new("d")));
        assert!(!cli.man);
        assert_eq!(cli.completions, None);
        assert!(cli.command.is_none());

        let cli = Cli::parse_from_args(["dsplr"]).unwrap();
        assert_eq!(cli.backend, None);
        assert_eq!(cli.completions, None);
        assert!(!cli.man);
        assert_eq!(cli.man_dir, None);
        assert!(cli.command.is_none());

        for args in [
            ["dsplr", "--backend", "wlr", "list"],
            ["dsplr", "list", "--backend", "wlr"],
        ] {
            let cli = Cli::parse_from_args(args).unwrap();
            assert_eq!(cli.backend, Some(Named::Wlr));
            assert_eq!(cli.completions, None);
            assert!(!cli.man);
            assert!(matches!(cli.command, Some(Command::List { json: false })));
        }

        for args in [
            &["dsplr", "--completions", "bash", "--man"][..],
            &["dsplr", "--completions", "bash", "list"],
            &["dsplr", "--man", "list"],
            &["dsplr", "--man", "--backend", "wlr"],
            &["dsplr", "--backend", "wlr", "--man"],
            &["dsplr", "--completions", "zsh", "--backend", "wlr"],
            &["dsplr", "--backend", "wlr", "--completions", "zsh"],
            &["dsplr", "--man-dir", "d", "--man"],
            &["dsplr", "--man-dir", "d", "--completions", "bash"],
            &["dsplr", "--man-dir", "d", "list"],
            &["dsplr", "--man-dir", "d", "--backend", "wlr"],
        ] {
            let error = Cli::parse_from_args(args).unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::ArgumentConflict,
                "{args:?}: {error}"
            );
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
        }

        for (args, expected_kind) in [
            (
                &["dsplr", "list", "--completions", "bash"][..],
                ErrorKind::UnknownArgument,
            ),
            (&["dsplr", "list", "--man"], ErrorKind::UnknownArgument),
            (
                &["dsplr", "list", "--man-dir", "d"],
                ErrorKind::UnknownArgument,
            ),
            (&["dsplr", "--completions", "tcsh"], ErrorKind::InvalidValue),
        ] {
            let error = Cli::parse_from_args(args).unwrap_err();
            assert_eq!(error.kind(), expected_kind, "{args:?}: {error}");
            assert_eq!(error.exit_code(), Exit::Usage as i32, "{args:?}: {error}");
        }
    }

    #[test]
    fn write_to_ignores_broken_pipe_and_fails_on_other_io_errors() {
        struct FailingWriter {
            on_write: Option<io::ErrorKind>,
            on_flush: Option<io::ErrorKind>,
        }

        impl Write for FailingWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                match self.on_write {
                    Some(kind) => Err(io::Error::new(kind, "write failed")),
                    None => Ok(buf.len()),
                }
            }

            fn flush(&mut self) -> io::Result<()> {
                match self.on_flush {
                    Some(kind) => Err(io::Error::new(kind, "flush failed")),
                    None => Ok(()),
                }
            }
        }

        let mut buf = Vec::new();
        assert_eq!(write_to(&mut buf, b"ok"), None);
        assert_eq!(buf, b"ok");

        let mut broken_write = FailingWriter {
            on_write: Some(io::ErrorKind::BrokenPipe),
            on_flush: None,
        };
        assert_eq!(write_to(&mut broken_write, b"hello"), None);

        let mut broken_flush = FailingWriter {
            on_write: None,
            on_flush: Some(io::ErrorKind::BrokenPipe),
        };
        assert_eq!(write_to(&mut broken_flush, b"hello"), None);

        let mut other_err = FailingWriter {
            on_write: Some(io::ErrorKind::StorageFull),
            on_flush: None,
        };
        assert_eq!(write_to(&mut other_err, b"hello"), Some(Exit::Failure));
    }

    #[test]
    fn exit_codes_are_the_documented_numbers() {
        assert_eq!(ExitCode::from(Exit::Success), ExitCode::from(0));
        assert_eq!(ExitCode::from(Exit::Failure), ExitCode::from(1));
        assert_eq!(ExitCode::from(Exit::Usage), ExitCode::from(2));
        assert_eq!(ExitCode::from(Exit::Refused), ExitCode::from(3));
        assert_eq!(ExitCode::from(Exit::BackendRefused), ExitCode::from(4));
        assert_eq!(ExitCode::from(Exit::Reverted), ExitCode::from(5));
        assert_eq!(ExitCode::from(Exit::NoBackend), ExitCode::from(6));
        assert_eq!(ExitCode::from(Exit::NoProfile), ExitCode::from(7));
    }
}
