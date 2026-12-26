//! Hyprland's `monitors.lua`: one `hl.monitor({ … })` call per output, read
//! from Hyprland v0.56.2's `hlMonitor` binding and its monitor rule parsers
//! (`src/config/lua/bindings/LuaBindingsConfigRules.cpp`,
//! `src/config/shared/monitor/Parser.cpp`).

mod lua;
mod read;
mod save;
mod write;

use dsplr_model::{
    Layout,
    OutputEntry,
    OutputId,
};

pub use read::{
    ReadError,
    ReadErrorKind,
    read_monitors_lua,
};
pub use save::{
    REQUIRE_LINE,
    SaveError,
    save,
};
pub use write::{
    WriteError,
    monitor_call,
    monitor_calls,
};

/// How the file names each monitor. Either way, a monitor without a serial,
/// or one sharing its description with another monitor in the layout, is
/// named by its connector:
/// Hyprland matches `desc:` by prefix (so a description without a serial
/// would catch every monitor of that model) and applies the last of two
/// identical `desc:` rules to both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MonitorNaming {
    /// `desc:<make model serial>`, so a monitor keeps its settings on
    /// another port. The owner's default.
    #[default]
    Description,
    /// The connector (`HDMI-A-1`), as nwg-displays writes, so the settings
    /// stay with the port.
    Connector,
}

/// A `monitors.lua` as dsplr reads and writes it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonitorsLua {
    pub layout: Layout,
    /// The catch-all `hl.monitor({ output = "", … })` calls for monitors the
    /// file does not name, in file order, each kept as its text, since their
    /// `preferred` and `auto` values have no place in a `Layout`. Every one
    /// is kept, not only the last: Hyprland merges a rule onto the one
    /// before it of the same name, field by field, so an earlier call's
    /// fields still count where a later one leaves them out.
    pub catch_alls: Vec<String>,
    /// Rules a layout cannot hold, written as their text in place of the
    /// layout entry with that `output` name, which only gives their place:
    /// a save keeps a monitor's rule this way while it is not connected.
    pub verbatim: Vec<(String, String)>,
    /// Fields dsplr does not write, each as Lua `key = value`, added to the
    /// call for the layout entry with that `output` name: what a save
    /// carries over from the old rule.
    pub extras: Vec<(String, Vec<String>)>,
}

/// The description to name an entry's monitor by: only when it has a
/// serial, since Hyprland matches `desc:` by prefix and a description without
/// one would catch every monitor of that model.
fn description_of(entry: &OutputEntry) -> Option<String> {
    match &entry.id {
        OutputId::Connector(_) => None,
        OutputId::Edid { serial, .. } if serial.trim().is_empty() => None,
        OutputId::Edid { .. } | OutputId::Description(_) => entry.description(),
    }
}

/// The `output` value naming `entry`, or `None` when it has no usable name.
///
/// Under [`MonitorNaming::Description`], a monitor with a serial is named by
/// `desc:<description>` when no other entry of `layout` has that
/// description, so its settings follow it to another port; else by its
/// connector, so two monitors reporting the same description each keep their
/// own (Hyprland would apply the last of two identical `desc:` rules to
/// both). A rule read from a file ([`OutputId::Description`]) keeps its
/// `desc:` name as it was read.
fn output_name(layout: &Layout, entry: &OutputEntry, naming: MonitorNaming) -> Option<String> {
    let by_description = || description_of(entry).map(|description| format!("desc:{description}"));
    let by_connector = || entry.connector().map(str::to_owned);
    match naming {
        MonitorNaming::Connector => by_connector().or_else(by_description),
        MonitorNaming::Description => {
            if matches!(entry.id, OutputId::Description(_)) {
                return by_description();
            }
            let own = description_of(entry);
            let usable = own.as_ref().filter(|own| {
                layout
                    .entries
                    .iter()
                    .filter(|other| description_of(other).as_ref() == Some(own))
                    .count()
                    == 1
            });
            usable
                .map(|description| format!("desc:{description}"))
                .or_else(by_connector)
                .or_else(|| own.map(|description| format!("desc:{description}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use dsplr_model::{
        Layout,
        Output,
        OutputEntry,
        OutputId,
        OutputState,
    };

    use super::{
        MonitorNaming,
        output_name,
    };

    fn entry(id: OutputId, output: Option<(&str, &str)>) -> OutputEntry {
        OutputEntry {
            id,
            output: output.map(|(connector, description)| Output {
                connector: connector.into(),
                description: description.into(),
                physical_size_mm: None,
                make: String::new(),
                model: String::new(),
                serial: String::new(),
                modes: vec![],
            }),
            state: OutputState::default(),
        }
    }

    fn edid(serial: &str) -> OutputId {
        OutputId::Edid {
            make: "AOC".into(),
            model: "Q27G4".into(),
            serial: serial.into(),
        }
    }

    fn layout_of(entries: Vec<OutputEntry>) -> Layout {
        Layout {
            entries,
            ..Default::default()
        }
    }

    #[test]
    fn description_naming_uses_the_reported_description() {
        let external = entry(
            edid("SERIAL0000001"),
            Some(("HDMI-A-1", "AOC Q27G4 SERIAL0000001")),
        );
        let layout = layout_of(vec![external.clone()]);
        assert_eq!(
            output_name(&layout, &external, MonitorNaming::Description).as_deref(),
            Some("desc:AOC Q27G4 SERIAL0000001")
        );
        assert_eq!(
            output_name(&layout, &external, MonitorNaming::Connector).as_deref(),
            Some("HDMI-A-1")
        );
    }

    #[test]
    fn without_hardware_facts_the_description_is_rebuilt_without_commas() {
        let file_entry = entry(
            OutputId::Edid {
                make: "Dell, Inc.".into(),
                model: "U2720Q".into(),
                serial: "ABC123".into(),
            },
            None,
        );
        let layout = layout_of(vec![file_entry.clone()]);
        assert_eq!(
            output_name(&layout, &file_entry, MonitorNaming::Description).as_deref(),
            Some("desc:Dell Inc. U2720Q ABC123")
        );
        // No connector is known, so connector naming falls back to it too.
        assert_eq!(
            output_name(&layout, &file_entry, MonitorNaming::Connector).as_deref(),
            Some("desc:Dell Inc. U2720Q ABC123")
        );
    }

    /// An empty `desc:` matches every monitor, and a description without a
    /// serial every monitor of that model; neither may ever be written.
    #[test]
    fn a_monitor_without_a_serial_is_named_by_its_connector() {
        let panel = entry(
            OutputId::Connector("eDP-1".into()),
            Some(("eDP-1", "BOE 0x0AFC")),
        );
        let blank_serial = entry(edid("  "), Some(("DP-2", "AOC Q27G4")));
        let blank_description = entry(OutputId::Description(" ".into()), None);
        let layout = layout_of(vec![
            panel.clone(),
            blank_serial.clone(),
            blank_description.clone(),
        ]);
        assert_eq!(
            output_name(&layout, &panel, MonitorNaming::Description).as_deref(),
            Some("eDP-1")
        );
        assert_eq!(
            output_name(&layout, &blank_serial, MonitorNaming::Description).as_deref(),
            Some("DP-2")
        );
        assert_eq!(
            output_name(&layout, &blank_description, MonitorNaming::Description),
            None
        );
    }

    /// Two monitors reporting the same description would get two identical
    /// `desc:` rules and Hyprland would apply the last to both, so each
    /// falls back to its connector; a monitor with its own description in
    /// the same layout keeps `desc:`.
    #[test]
    fn monitors_sharing_a_description_are_named_by_connector() {
        let twin = |connector: &str| entry(edid("0"), Some((connector, "AOC Q27G4 0")));
        let unique = entry(
            edid("SERIAL0000001"),
            Some(("HDMI-A-1", "AOC Q27G4 SERIAL0000001")),
        );
        let layout = layout_of(vec![twin("DP-1"), twin("DP-2"), unique]);
        assert_eq!(
            output_name(&layout, &layout.entries[0], MonitorNaming::Description).as_deref(),
            Some("DP-1")
        );
        assert_eq!(
            output_name(&layout, &layout.entries[1], MonitorNaming::Description).as_deref(),
            Some("DP-2")
        );
        assert_eq!(
            output_name(&layout, &layout.entries[2], MonitorNaming::Description).as_deref(),
            Some("desc:AOC Q27G4 SERIAL0000001")
        );
    }

    /// Without a connector to fall back to, duplicate descriptions still
    /// write as `desc:` rather than failing with no name.
    #[test]
    fn duplicate_descriptions_without_a_connector_fall_back_to_description() {
        let layout = layout_of(vec![entry(edid("0"), None), entry(edid("0"), None)]);
        assert_eq!(
            output_name(&layout, &layout.entries[0], MonitorNaming::Description).as_deref(),
            Some("desc:AOC Q27G4 0")
        );
        assert_eq!(
            output_name(&layout, &layout.entries[1], MonitorNaming::Description).as_deref(),
            Some("desc:AOC Q27G4 0")
        );
    }

    /// A `desc:` rule read from a file is kept as it was read.
    #[test]
    fn a_description_read_from_a_file_is_kept() {
        let read = entry(OutputId::Description("Dell Inc. U2720Q ABC".into()), None);
        let other = entry(
            edid("SERIAL0000001"),
            Some(("HDMI-A-1", "AOC Q27G4 SERIAL0000001")),
        );
        let layout = layout_of(vec![read.clone(), other.clone()]);
        assert_eq!(
            output_name(&layout, &read, MonitorNaming::Description).as_deref(),
            Some("desc:Dell Inc. U2720Q ABC")
        );
        assert_eq!(
            output_name(&layout, &other, MonitorNaming::Description).as_deref(),
            Some("desc:AOC Q27G4 SERIAL0000001")
        );
    }
}
