//! Reading a `monitors.lua`, dsplr's own or nwg-displays', back into a
//! layout. Calls for the same `output` merge, a later field winning, as
//! Hyprland merges a rule onto the existing one of that name.
//!
//! A setting dsplr has no place for (Hyprland's SDR and luminance keys,
//! `reserved`, an `auto` position or a `preferred` mode, `vrr = 3`, or any
//! setting beside `disabled = true`) is never dropped. [`read_monitors_lua`]
//! refuses the file, naming it; [`read_rules`], which a save reads with,
//! keeps each output's rule apart, so one dsplr cannot hold is carried over
//! as its text and a key dsplr does not write as Lua.

use dsplr_model::{
    AdaptiveSync,
    Mode,
    ModeSpec,
    OutputEntry,
    OutputId,
    OutputState,
    Transform,
    is_valid_scale,
};

use super::MonitorsLua;
use super::lua::{
    self,
    Value,
};
use super::write::lua_string;

/// Why a `monitors.lua` could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("monitors.lua line {line}: {kind}")]
pub struct ReadError {
    pub line: usize,
    pub kind: ReadErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadErrorKind {
    #[error("{0}")]
    Syntax(String),
    #[error("an `hl.monitor` call names no `output`")]
    MissingOutput,
    #[error("`{0}` is a setting dsplr cannot keep, so the file is not read rather than lose it")]
    UnsupportedField(String),
    #[error("`{field} = {value}` has no place in a dsplr layout yet")]
    UnsupportedValue { field: String, value: String },
    #[error(
        "`{0}` is set on a disabled output, and a dsplr layout keeps nothing but `disabled` for one"
    )]
    SettingOnDisabled(String),
    #[error("`{field} = {value}` is not a value Hyprland takes there")]
    InvalidValue { field: String, value: String },
}

/// One field's value and the line it is on.
type Located = (Value, usize);

/// The fields of every call for one output, merged, later ones winning.
#[derive(Default)]
struct Rule {
    disabled: Option<Located>,
    mode: Option<Located>,
    position: Option<Located>,
    scale: Option<Located>,
    transform: Option<Located>,
    vrr: Option<Located>,
    mirror: Option<Located>,
    bitdepth: Option<Located>,
    cm: Option<Located>,
}

/// The keys a save carries from a rule it cannot read onto the new rule for
/// the same monitor, where the layout leaves them unknown: Hyprland reports
/// none of them as rules.
const CARRIED: [&str; 3] = ["vrr", "bitdepth", "cm"];

/// One output's rule in a `monitors.lua`: every call naming it, merged.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadRule {
    /// Its `output` value, as the file writes it.
    pub name: String,
    /// It as a layout entry, or why it cannot be one. Keys dsplr does not
    /// know are left to [`ReadRule::unknown`], not counted against it.
    pub entry: Result<OutputEntry, ReadError>,
    /// Each key dsplr does not know, the last value of each.
    pub unknown: Vec<Unknown>,
    /// Its [`CARRIED`] keys as Lua `key = value` fields.
    pub carried: Vec<(&'static str, String)>,
    /// Its calls, each as the file writes it, one per line.
    pub text: String,
}

/// A key dsplr does not know, in a rule.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Unknown {
    pub key: String,
    /// It as a Lua `key = value` field, with its last value.
    pub lua: String,
    /// The line it is first set on.
    pub line: usize,
}

/// One output's calls as they are read, before they become a [`ReadRule`].
struct Gathered {
    name: String,
    /// The line of its first call.
    line: usize,
    rule: Rule,
    unknown: Vec<Unknown>,
    texts: Vec<String>,
}

/// A `monitors.lua` read rule by rule ([`read_rules`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadFile {
    pub rules: Vec<ReadRule>,
    /// As [`MonitorsLua::catch_alls`].
    pub catch_alls: Vec<String>,
}

/// Reads a `monitors.lua`.
///
/// Adaptive sync reads back as not set when the file leaves `vrr` out or
/// sets it to -1 (no override), and as automatic for 2 (fullscreen only). 3
/// (fullscreen video and games) is an error: a layout has only one
/// automatic, which is written back as 2.
///
/// # Errors
///
/// On Lua outside `hl.monitor` calls, and on any setting or value the layout
/// cannot hold; the error names the line.
pub fn read_monitors_lua(source: &str) -> Result<MonitorsLua, ReadError> {
    let file = read_rules(source)?;
    let mut entries = Vec::new();
    for rule in file.rules {
        if let Some(unknown) = rule.unknown.into_iter().min_by_key(|unknown| unknown.line) {
            return Err(ReadError {
                line: unknown.line,
                kind: ReadErrorKind::UnsupportedField(unknown.key),
            });
        }
        entries.push(rule.entry?);
    }
    Ok(MonitorsLua {
        layout: dsplr_model::Layout {
            entries,
            ..Default::default()
        },
        catch_alls: file.catch_alls,
        ..Default::default()
    })
}

/// Reads a `monitors.lua` rule by rule: a rule dsplr cannot hold, or a key
/// it does not know, is kept in its [`ReadRule`] rather than refusing the
/// file.
///
/// # Errors
///
/// Only on what spoils the file as a whole: Lua outside `hl.monitor` calls,
/// and a call naming no `output`, or naming it with something not a string.
pub(super) fn read_rules(source: &str) -> Result<ReadFile, ReadError> {
    let calls = lua::parse(source).map_err(|error| ReadError {
        line: error.line,
        kind: ReadErrorKind::Syntax(error.message),
    })?;
    let mut catch_alls = Vec::new();
    let mut rules: Vec<Gathered> = Vec::new();
    for call in calls {
        let Some((output, line)) = call
            .fields
            .iter()
            .rev()
            .find(|field| field.key == "output")
            .map(|field| (field.value.clone(), field.line))
        else {
            return Err(ReadError {
                line: call.line,
                kind: ReadErrorKind::MissingOutput,
            });
        };
        let Value::Str(output) = output else {
            return Err(invalid("output", &output, line));
        };
        if output.is_empty() {
            catch_alls.push(call.text);
            continue;
        }
        let index = match rules.iter().position(|gathered| gathered.name == output) {
            Some(index) => index,
            None => {
                rules.push(Gathered {
                    name: output,
                    line,
                    rule: Rule::default(),
                    unknown: Vec::new(),
                    texts: Vec::new(),
                });
                rules.len() - 1
            }
        };
        let Gathered {
            rule,
            unknown,
            texts,
            ..
        } = &mut rules[index];
        texts.push(call.text);
        for field in call.fields {
            let slot = match field.key.as_str() {
                "output" => continue,
                "disabled" => &mut rule.disabled,
                "mode" => &mut rule.mode,
                "position" => &mut rule.position,
                "scale" => &mut rule.scale,
                "transform" => &mut rule.transform,
                "vrr" => &mut rule.vrr,
                "mirror" => &mut rule.mirror,
                "bitdepth" => &mut rule.bitdepth,
                "cm" => &mut rule.cm,
                _ => {
                    let lua = format!("{} = {}", field.key, lua_value(&field.value));
                    match unknown.iter_mut().find(|known| known.key == field.key) {
                        // A later value wins, as Hyprland merges it.
                        Some(known) => known.lua = lua,
                        None => unknown.push(Unknown {
                            key: field.key,
                            lua,
                            line: field.line,
                        }),
                    }
                    continue;
                }
            };
            *slot = Some((field.value, field.line));
        }
    }
    let rules = rules
        .into_iter()
        .map(|gathered| {
            let Gathered {
                name,
                line,
                rule,
                unknown,
                texts,
            } = gathered;
            let carried = CARRIED
                .into_iter()
                .filter_map(|key| {
                    let value = match key {
                        "vrr" => rule.vrr.as_ref(),
                        "bitdepth" => rule.bitdepth.as_ref(),
                        _ => rule.cm.as_ref(),
                    }?;
                    Some((key, format!("{key} = {}", lua_value(&value.0))))
                })
                .collect();
            ReadRule {
                entry: entry(&name, line, rule),
                name,
                unknown,
                carried,
                text: texts.join("\n"),
            }
        })
        .collect();
    Ok(ReadFile { rules, catch_alls })
}

/// `value` as Lua source.
fn lua_value(value: &Value) -> String {
    match value {
        Value::Str(text) => lua_string(text),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
    }
}

fn entry(name: &str, line: usize, rule: Rule) -> Result<OutputEntry, ReadError> {
    let id = output_id(name).ok_or_else(|| unsupported("output", "\"desc:\"", line))?;
    let disabled = match rule.disabled {
        None => false,
        Some((Value::Bool(disabled), _)) => disabled,
        Some((value, line)) => return Err(invalid("disabled", &value, line)),
    };
    let mut state = OutputState {
        enabled: !disabled,
        ..OutputState::default()
    };
    if disabled {
        let Rule {
            disabled: _,
            mode,
            position,
            scale,
            transform,
            vrr,
            mirror,
            bitdepth,
            cm,
        } = rule;
        let others = [
            ("mode", mode),
            ("position", position),
            ("scale", scale),
            ("transform", transform),
            ("vrr", vrr),
            ("mirror", mirror),
            ("bitdepth", bitdepth),
            ("cm", cm),
        ];
        if let Some((field, (_, line))) = others
            .into_iter()
            .filter_map(|(field, value)| value.map(|value| (field, value)))
            .min_by_key(|(_, (_, line))| *line)
        {
            return Err(ReadError {
                line,
                kind: ReadErrorKind::SettingOnDisabled(field.to_owned()),
            });
        }
        return Ok(OutputEntry {
            id,
            output: None,
            state,
        });
    }
    state.mode = Some(mode(rule.mode, line)?);
    (state.x, state.y) = position(rule.position, line)?;
    state.scale = scale(rule.scale, line)?;
    if let Some((value, line)) = rule.transform {
        state.transform = integer(&value)
            .and_then(|n| u32::try_from(n).ok())
            .and_then(Transform::from_wayland)
            .ok_or_else(|| invalid("transform", &value, line))?;
    }
    if let Some((value, line)) = rule.vrr {
        state.adaptive_sync = match integer(&value) {
            Some(-1) => None,
            Some(0) => Some(AdaptiveSync::Off),
            Some(1) => Some(AdaptiveSync::On),
            Some(2) => Some(AdaptiveSync::Automatic),
            Some(3) => return Err(unsupported("vrr", "3", line)),
            _ => return Err(invalid("vrr", &value, line)),
        };
    }
    if let Some((value, line)) = rule.mirror {
        let Value::Str(source) = &value else {
            return Err(invalid("mirror", &value, line));
        };
        if !source.is_empty() {
            state.mirror_of =
                Some(output_id(source).ok_or_else(|| unsupported("mirror", "\"desc:\"", line))?);
        }
    }
    if let Some((value, line)) = rule.bitdepth {
        state.bit_depth = Some(
            integer(&value)
                .and_then(|n| u8::try_from(n).ok())
                .ok_or_else(|| invalid("bitdepth", &value, line))?,
        );
    }
    if let Some((value, line)) = rule.cm {
        let Value::Str(preset) = value else {
            return Err(invalid("cm", &value, line));
        };
        state.colour_preset = Some(preset);
    }
    Ok(OutputEntry {
        id,
        output: None,
        state,
    })
}

/// `desc:X` as a description, anything else as a connector. `None` for an
/// empty description, which Hyprland matches against every monitor.
pub(super) fn output_id(name: &str) -> Option<OutputId> {
    match name.strip_prefix("desc:") {
        Some(description) => {
            let description = description.trim();
            (!description.is_empty()).then(|| OutputId::Description(description.to_owned()))
        }
        None => Some(OutputId::Connector(name.to_owned())),
    }
}

/// `WxH@R`, the refresh in hertz with an optional `Hz` after it
/// ([`ModeSpec`]). Hyprland's other forms (`preferred`, `highres`, a modeline, or
/// no refresh) pick a mode from the live monitor, which a file has no list
/// of, so they are refused.
fn mode(field: Option<Located>, line: usize) -> Result<Mode, ReadError> {
    let Some((value, line)) = field else {
        return Err(unsupported("mode", "\"preferred\" (the default)", line));
    };
    let Value::Str(text) = &value else {
        return Err(invalid("mode", &value, line));
    };
    let parsed = text
        .strip_suffix("Hz")
        .unwrap_or(text)
        .parse::<ModeSpec>()
        .ok()
        .and_then(ModeSpec::to_mode);
    parsed.ok_or_else(|| unsupported("mode", &render(&value), line))
}

/// `XxY`. `auto` and its variants place the monitor next to the others when
/// Hyprland applies the rule, so a file does not say where it is.
fn position(field: Option<Located>, line: usize) -> Result<(i32, i32), ReadError> {
    let Some((value, line)) = field else {
        return Err(unsupported("position", "\"auto\" (the default)", line));
    };
    let Value::Str(text) = &value else {
        return Err(invalid("position", &value, line));
    };
    let parsed = text
        .split_once('x')
        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    parsed.ok_or_else(|| unsupported("position", &render(&value), line))
}

/// A number, as a Lua number or a numeric string. `auto` lets Hyprland pick,
/// which a layout cannot hold.
fn scale(field: Option<Located>, line: usize) -> Result<f64, ReadError> {
    let Some((value, line)) = field else {
        return Err(unsupported("scale", "\"auto\" (the default)", line));
    };
    let scale = match &value {
        Value::Number(scale) => Some(*scale),
        Value::Str(text) => text.parse().ok(),
        Value::Bool(_) => None,
    };
    match scale {
        Some(scale) if is_valid_scale(scale) => Ok(scale),
        _ => Err(unsupported("scale", &render(&value), line)),
    }
}

/// A Lua number with no fractional part, as an integer.
fn integer(value: &Value) -> Option<i64> {
    match value {
        // Whole and inside i64's range, checked first, so the cast is exact.
        #[allow(clippy::cast_possible_truncation)]
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 9.0e15 => Some(*n as i64),
        _ => None,
    }
}

/// A value as it would read in Lua, for an error message.
fn render(value: &Value) -> String {
    match value {
        Value::Str(text) => format!("{text:?}"),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
    }
}

fn invalid(field: &str, value: &Value, line: usize) -> ReadError {
    ReadError {
        line,
        kind: ReadErrorKind::InvalidValue {
            field: field.to_owned(),
            value: render(value),
        },
    }
}

fn unsupported(field: &str, value: &str, line: usize) -> ReadError {
    ReadError {
        line,
        kind: ReadErrorKind::UnsupportedValue {
            field: field.to_owned(),
            value: value.to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use dsplr_model::{
        AdaptiveSync,
        Layout,
        Mode,
        OutputEntry,
        OutputId,
        OutputState,
        Transform,
    };

    use super::{
        ReadError,
        ReadErrorKind,
        read_monitors_lua,
        read_rules,
    };
    use crate::hyprland::{
        MonitorNaming,
        MonitorsLua,
        monitor_calls,
    };

    /// The owner's `monitors.lua` as nwg-displays generated it, serial
    /// masked to the same length.
    const NWG_DISPLAYS: &str = include_str!("fixtures/nwg-displays-monitors.lua");

    #[test]
    fn the_nwg_displays_file_reads_as_the_owners_layout() {
        let file = read_monitors_lua(NWG_DISPLAYS).unwrap();
        assert_eq!(
            file,
            MonitorsLua {
                layout: Layout {
                    entries: vec![
                        OutputEntry {
                            id: OutputId::Connector("eDP-1".into()),
                            output: None,
                            state: OutputState {
                                enabled: false,
                                ..OutputState::default()
                            },
                        },
                        OutputEntry {
                            id: OutputId::Connector("HDMI-A-1".into()),
                            output: None,
                            state: OutputState {
                                mode: Some(Mode::new(2560, 1440, 120_000)),
                                ..OutputState::default()
                            },
                        },
                    ],
                    ..Default::default()
                },
                catch_alls: Vec::new(),
                ..Default::default()
            }
        );
    }

    #[test]
    fn what_dsplr_writes_reads_back_the_same() {
        let file = MonitorsLua {
            layout: Layout {
                entries: vec![
                    OutputEntry {
                        id: OutputId::Connector("eDP-1".into()),
                        output: None,
                        state: OutputState {
                            mode: Some(Mode::new(1920, 1080, 59_940)),
                            x: -1920,
                            y: 180,
                            scale: 1.25,
                            transform: Transform::Rotate270,
                            adaptive_sync: Some(AdaptiveSync::On),
                            bit_depth: Some(10),
                            colour_preset: Some("srgb".into()),
                            ..OutputState::default()
                        },
                    },
                    OutputEntry {
                        id: OutputId::Description("AOC Q27G4 SERIAL0000001".into()),
                        output: None,
                        state: OutputState {
                            mode: Some(Mode::new(2560, 1440, 143_998)),
                            adaptive_sync: Some(AdaptiveSync::Automatic),
                            mirror_of: Some(OutputId::Connector("eDP-1".into())),
                            ..OutputState::default()
                        },
                    },
                    OutputEntry {
                        id: OutputId::Connector("DP-3".into()),
                        output: None,
                        state: OutputState {
                            enabled: false,
                            ..OutputState::default()
                        },
                    },
                ],
                ..Default::default()
            },
            catch_alls: vec![
                r#"hl.monitor({ output = "", mode = "preferred", position = "auto", scale = 1 })"#
                    .into(),
                r#"hl.monitor({ output = "", position = "auto-right" })"#.into(),
            ],
            ..Default::default()
        };
        let text = monitor_calls(&file, MonitorNaming::Description).unwrap();
        assert_eq!(read_monitors_lua(&text).unwrap(), file);
    }

    #[test]
    fn later_calls_for_the_same_output_win_field_by_field_and_every_catch_all_is_kept() {
        let file = read_monitors_lua(
            r#"
hl.monitor({ output = "DP-1", mode = "1920x1080@60", position = "0x0", scale = 1, vrr = 1 })
hl.monitor({ output = "DP-1", position = "1920x0" })
hl.monitor({ output = "", mode = "preferred" })
hl.monitor({ output = "", mode = "highres" })
"#,
        )
        .unwrap();
        let state = &file.layout.entries[0].state;
        assert_eq!(file.layout.entries.len(), 1);
        assert_eq!(
            (state.x, state.adaptive_sync),
            (1920, Some(AdaptiveSync::On))
        );
        // Hyprland merges them too, so the first's fields still count where
        // the second leaves them out: both are kept, in order.
        assert_eq!(
            file.catch_alls,
            [
                r#"hl.monitor({ output = "", mode = "preferred" })"#,
                r#"hl.monitor({ output = "", mode = "highres" })"#
            ]
        );
    }

    #[test]
    fn fullscreen_only_vrr_reads_as_automatic_and_video_and_games_is_refused() {
        let text = |vrr: u8| {
            format!(
                "hl.monitor({{ output = \"DP-1\", mode = \"1920x1080@60\", position = \"0x0\", scale = 1, vrr = {vrr} }})"
            )
        };
        let file = read_monitors_lua(&text(2)).unwrap();
        assert_eq!(
            file.layout.entries[0].state.adaptive_sync,
            Some(AdaptiveSync::Automatic)
        );
        // Read as automatic, it would be written back as 2.
        assert!(matches!(
            error(&text(3)).kind,
            ReadErrorKind::UnsupportedValue { ref field, ref value } if field == "vrr" && value == "3"
        ));
    }

    #[test]
    fn a_setting_beside_disabled_is_an_error_not_a_loss() {
        assert_eq!(
            error("hl.monitor({ output = \"DP-1\", disabled = true,\n  scale = 2 })"),
            ReadError {
                line: 2,
                kind: ReadErrorKind::SettingOnDisabled("scale".into()),
            }
        );
        // Merged from two calls, as Hyprland merges them.
        let merged = "hl.monitor({ output = \"DP-1\", mode = \"1920x1080@60\", position = \"0x0\", scale = 1 })\nhl.monitor({ output = \"DP-1\", disabled = true })";
        assert!(matches!(
            error(merged).kind,
            ReadErrorKind::SettingOnDisabled(ref field) if field == "mode"
        ));
        // `disabled = false` beside settings is an enabled output.
        assert!(read_monitors_lua("hl.monitor({ output = \"DP-1\", disabled = false, mode = \"1920x1080@60\", position = \"0x0\", scale = 1 })").is_ok());
    }

    fn error(source: &str) -> ReadError {
        read_monitors_lua(source).unwrap_err()
    }

    #[test]
    fn a_setting_dsplr_cannot_keep_is_an_error_not_a_loss() {
        assert_eq!(
            error("hl.monitor({ output = \"DP-1\",\n  sdrbrightness = 1.2 })"),
            ReadError {
                line: 2,
                kind: ReadErrorKind::UnsupportedField("sdrbrightness".into()),
            }
        );
        fn kind(source: &str) -> ReadErrorKind {
            error(source).kind
        }
        assert!(matches!(
            kind(r#"hl.monitor({ output = "DP-1", mode = "preferred", position = "0x0", scale = 1 })"#),
            ReadErrorKind::UnsupportedValue { ref field, .. } if field == "mode"
        ));
        assert!(matches!(
            kind(r#"hl.monitor({ output = "DP-1", mode = "1920x1080@60", position = "auto", scale = 1 })"#),
            ReadErrorKind::UnsupportedValue { ref field, .. } if field == "position"
        ));
        assert!(matches!(
            kind(r#"hl.monitor({ output = "DP-1", mode = "1920x1080@60", position = "0x0" })"#),
            ReadErrorKind::UnsupportedValue { ref field, .. } if field == "scale"
        ));
        assert!(matches!(
            kind(r#"hl.monitor({ output = "desc: ", disabled = true })"#),
            ReadErrorKind::UnsupportedValue { ref field, .. } if field == "output"
        ));
        for mode in [
            "1920x1080",
            "1920x1080@1e2",
            "1920x1080@60HzHz",
            "1920x1080@inf",
        ] {
            let source = format!(
                r#"hl.monitor({{ output = "DP-1", mode = "{mode}", position = "0x0", scale = 1 }})"#
            );
            assert!(
                matches!(
                    kind(&source),
                    ReadErrorKind::UnsupportedValue { ref field, .. } if field == "mode"
                ),
                "{mode}"
            );
        }
    }

    /// Read rule by rule, what the strict reader refuses is kept: an unknown
    /// key as Lua, a rule a layout cannot hold as its error and its text.
    #[test]
    fn read_rule_by_rule_nothing_is_refused_or_lost() {
        let source = "hl.monitor({ output = \"DP-1\", mode = \"1920x1080@60\", position = \"0x0\", scale = 1, icc = \"/a.icc\" })\nhl.monitor({ output = \"DP-1\", icc = \"/b.icc\" })\nhl.monitor({ output = \"DP-2\", mode = \"preferred\", position = \"auto\", scale = 1, vrr = 3, cm = \"hdr\" })\n";
        let file = read_rules(source).unwrap();
        assert_eq!(file.rules.len(), 2);

        let dp1 = &file.rules[0];
        assert!(dp1.entry.is_ok());
        let unknown: Vec<_> = dp1
            .unknown
            .iter()
            .map(|u| (u.key.as_str(), u.lua.as_str(), u.line))
            .collect();
        assert_eq!(
            unknown,
            [("icc", "icc = \"/b.icc\"", 1)],
            "the later value, the first line"
        );
        assert_eq!(dp1.text.lines().count(), 2, "both calls");

        let dp2 = &file.rules[1];
        assert!(matches!(
            &dp2.entry,
            Err(ReadError { kind: ReadErrorKind::UnsupportedValue { field, .. }, .. }) if field == "mode"
        ));
        assert_eq!(
            dp2.carried,
            [
                ("vrr", "vrr = 3".to_owned()),
                ("cm", "cm = \"hdr\"".to_owned())
            ]
        );
        assert_eq!(dp2.text, source.lines().nth(2).unwrap());

        // The strict reader refuses the same file.
        assert!(matches!(
            error(source).kind,
            ReadErrorKind::UnsupportedField(ref key) if key == "icc"
        ));
    }

    #[test]
    fn a_mode_reads_with_or_without_its_hz() {
        for mode in ["1920x1080@59.94", "1920x1080@59.94Hz"] {
            let text = format!(
                r#"hl.monitor({{ output = "DP-1", mode = "{mode}", position = "0x0", scale = 1 }})"#
            );
            let layout = read_monitors_lua(&text).expect("reads").layout;
            assert_eq!(
                layout.entries[0].state.mode,
                Some(Mode::new(1920, 1080, 59_940)),
                "{mode}"
            );
        }
    }

    #[test]
    fn a_value_hyprland_would_refuse_is_an_error() {
        fn kind(source: &str) -> ReadErrorKind {
            error(source).kind
        }
        let base = r#"output = "DP-1", mode = "1920x1080@60", position = "0x0", scale = 1"#;
        for (field, value) in [
            ("transform", "8"),
            ("transform", "1.5"),
            ("vrr", "4"),
            ("bitdepth", "300"),
            ("disabled", "\"yes\""),
            ("mirror", "1"),
            ("cm", "true"),
        ] {
            let source = format!("hl.monitor({{ {base}, {field} = {value} }})");
            assert!(
                matches!(
                    kind(&source),
                    ReadErrorKind::InvalidValue { field: ref f, .. } if f == field
                ),
                "{field} = {value}"
            );
        }
        assert_eq!(
            error("\nhl.monitor({ mode = \"1920x1080@60\" })"),
            ReadError {
                line: 2,
                kind: ReadErrorKind::MissingOutput,
            }
        );
        assert!(matches!(kind("print(1)"), ReadErrorKind::Syntax(_)));
    }
}
