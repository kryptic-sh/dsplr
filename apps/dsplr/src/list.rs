//! `dsplr list`: the layout as text, one block per output.

use dsplr_model::{
    Layout,
    LayoutMode,
    Mode,
    OutputEntry,
};

/// The text `dsplr list` prints: a line first when positions count in
/// GNOME's physical layout mode, where an output's size is its mode's
/// whatever its scale.
pub fn describe(layout: &Layout) -> String {
    if layout.entries.is_empty() {
        return "no outputs\n".to_owned();
    }
    let mode = match layout.extent_mode() {
        LayoutMode::Logical => String::new(),
        LayoutMode::Physical => {
            "physical layout mode: each output is as big as its mode, whatever its scale\n"
                .to_owned()
        }
    };
    mode + &layout
        .entries
        .iter()
        .map(describe_entry)
        .collect::<String>()
}

/// The line `dsplr list` heads an output with, and other commands name one
/// by: its connector when it is known, else the name its identity carries,
/// then the description the backend reported (`DP-1: AOC Q27G4 SERIAL`).
pub fn heading(entry: &OutputEntry) -> String {
    let name = entry
        .output
        .as_ref()
        .map_or_else(|| entry.id.to_string(), |output| output.connector.clone());
    match &entry.output {
        Some(output) if !output.description.is_empty() => {
            format!("{name}: {}", output.description)
        }
        _ => name,
    }
}

fn describe_entry(entry: &OutputEntry) -> String {
    let mut lines = vec![heading(entry)];
    let state = &entry.state;
    if state.enabled {
        let mut settings = vec![
            state
                .mode
                .as_ref()
                .map_or_else(|| "no mode".to_owned(), Mode::describe),
            format!("position {},{}", state.x, state.y),
            format!("scale {}", state.scale),
            format!("transform {}", state.transform),
            format!(
                "adaptive sync {}",
                state
                    .adaptive_sync
                    .map_or_else(|| "unknown".to_owned(), |sync| sync.to_string())
            ),
        ];
        if let Some(source) = &state.mirror_of {
            settings.push(format!("mirrors {source}"));
        }
        if state.primary {
            settings.push("primary".to_owned());
        }
        lines.push(format!("  {}", settings.join(", ")));
    } else {
        lines.push("  disabled".to_owned());
    }
    if let Some(output) = entry.output.as_ref().filter(|o| !o.modes.is_empty()) {
        let modes: Vec<_> = output
            .modes
            .iter()
            .map(|mode| {
                if mode.preferred {
                    format!("{} (preferred)", mode.describe())
                } else {
                    mode.describe()
                }
            })
            .collect();
        lines.push(format!("  modes: {}", modes.join(", ")));
    }
    lines.into_iter().map(|line| line + "\n").collect()
}

#[cfg(test)]
mod tests {
    use dsplr_model::{
        AdaptiveSync,
        Layout,
        LayoutMode,
        Mode,
        Output,
        OutputEntry,
        OutputId,
        OutputState,
        Transform,
    };

    use super::describe;

    #[test]
    fn an_empty_layout_says_so() {
        assert_eq!(describe(&Layout::default()), "no outputs\n");
    }

    /// The owner's machine as the Hyprland backend reads it: the laptop panel
    /// disabled, the external monitor at 2560x1440 and 120 Hz.
    #[test]
    fn each_output_is_a_block_of_its_settings_and_modes() {
        let current = Mode::new(2560, 1440, 120_000);
        let mut preferred = Mode::new(2560, 1440, 143_998);
        preferred.preferred = true;
        let layout = Layout {
            entries: vec![
                OutputEntry {
                    id: OutputId::Connector("eDP-1".into()),
                    output: Some(Output {
                        connector: "eDP-1".into(),
                        description: String::new(),
                        physical_size_mm: None,
                        make: String::new(),
                        model: String::new(),
                        serial: String::new(),
                        modes: vec![],
                    }),
                    state: OutputState {
                        enabled: false,
                        ..OutputState::default()
                    },
                },
                OutputEntry {
                    id: OutputId::new("AOC", "Q27G2G4", "1A2B3C", "HDMI-A-1"),
                    output: Some(Output {
                        connector: "HDMI-A-1".into(),
                        description: "AOC Q27G2G4 1A2B3C".into(),
                        physical_size_mm: Some((600, 340)),
                        make: String::new(),
                        model: String::new(),
                        serial: String::new(),
                        modes: vec![preferred, current.clone()],
                    }),
                    state: OutputState {
                        mode: Some(current),
                        x: 1920,
                        scale: 1.25,
                        transform: Transform::Flipped90,
                        adaptive_sync: Some(AdaptiveSync::Automatic),
                        mirror_of: Some(OutputId::Connector("eDP-1".into())),
                        primary: true,
                        ..OutputState::default()
                    },
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            describe(&layout),
            "eDP-1\n  disabled\n\
             HDMI-A-1: AOC Q27G2G4 1A2B3C\n  \
             2560x1440 @ 120 Hz, position 1920,0, scale 1.25, transform flipped-90, \
             adaptive sync automatic, mirrors eDP-1, primary\n  \
             modes: 2560x1440 @ 143.998 Hz (preferred), 2560x1440 @ 120 Hz\n"
        );
    }

    #[test]
    fn a_physical_layout_says_so_first() {
        let layout = Layout {
            entries: vec![OutputEntry {
                id: OutputId::Connector("DP-1".into()),
                output: None,
                state: OutputState::default(),
            }],
            layout_mode: Some(LayoutMode::Physical),
        };
        assert!(
            describe(&layout).starts_with(
                "physical layout mode: each output is as big as its mode, whatever its scale\nDP-1\n"
            ),
            "{}",
            describe(&layout)
        );
    }

    #[test]
    fn an_entry_without_hardware_facts_is_named_by_its_identity() {
        let layout = Layout {
            entries: vec![OutputEntry {
                id: OutputId::new("AOC", "Q27G2G4", "1A2B3C", "DP-1"),
                output: None,
                state: OutputState::default(),
            }],
            ..Default::default()
        };
        assert_eq!(
            describe(&layout),
            "AOC Q27G2G4 1A2B3C\n  no mode, position 0,0, scale 1, transform normal, adaptive sync unknown\n"
        );
    }
}
