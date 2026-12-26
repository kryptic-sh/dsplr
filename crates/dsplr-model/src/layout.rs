use std::fmt;
use std::str::FromStr;

use serde::{
    Deserialize,
    Serialize,
};

use crate::name::{
    ParseNameError,
    parse_name,
};
use crate::{
    Capabilities,
    Mode,
    OutputId,
    Transform,
};

/// Two scales closer than this are the same scale. Backends report scales as
/// doubles or `wl_fixed`, so an exact comparison would tell two scales apart
/// over their last bit.
pub const SCALE_EPSILON: f64 = 1e-6;

/// Whether `scale` can be an output's scale: a finite number above zero.
pub fn is_valid_scale(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

/// Every monitor and its settings: the one struct the GUI edits, the CLI
/// prints, and every backend and config format converts to and from.
///
/// Apply, test, persist and profiles take a whole `Layout`, since every
/// desktop applies a configuration atomically. Fields will be added (the
/// fallback rule for unlisted monitors), so build one with
/// `..Default::default()`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layout {
    pub entries: Vec<OutputEntry>,
    /// How big an output is on the canvas, which is what its position is
    /// measured against, when the desktop or file says: GNOME's snapshots
    /// always do. `None` where the desktop has no layout modes (every other
    /// one, whose outputs are as big as [`LayoutMode::Logical`] says) and in
    /// a file that does not say, so a file read for another desktop takes
    /// that desktop's mode rather than asking for the logical one
    /// ([`Layout::extent_mode`]). The JSON form leaves `None` out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_mode: Option<LayoutMode>,
}

impl Layout {
    /// The layout mode outputs are sized by: the one it names, else the
    /// logical one.
    pub fn extent_mode(&self) -> LayoutMode {
        self.layout_mode.unwrap_or_default()
    }

    /// Drops each desktop-specific setting a backend without it
    /// (`capabilities`) could only refuse, where its value is the neutral
    /// one ([`NEUTRAL_COLOUR_PRESET`], [`NEUTRAL_BIT_DEPTH`],
    /// [`NEUTRAL_OVERSCAN`], [`NEUTRAL_RGB_RANGE`], [`NEUTRAL_ADAPTIVE_SYNC`]):
    /// what a layout read on Hyprland, KDE or wlroots says when nothing
    /// special is set, so a profile saved
    /// there applies elsewhere. Any other value is a request the desktop
    /// cannot honour, and stays for the backend to refuse.
    pub fn drop_neutral_unsupported(&mut self, capabilities: &Capabilities) {
        for entry in &mut self.entries {
            let state = &mut entry.state;
            if !capabilities.colour_preset
                && state.colour_preset.as_deref() == Some(NEUTRAL_COLOUR_PRESET)
            {
                state.colour_preset = None;
            }
            if !capabilities.bit_depth && state.bit_depth == Some(NEUTRAL_BIT_DEPTH) {
                state.bit_depth = None;
            }
            if !capabilities.overscan && state.overscan == Some(NEUTRAL_OVERSCAN) {
                state.overscan = None;
            }
            if !capabilities.rgb_range && state.rgb_range == Some(NEUTRAL_RGB_RANGE) {
                state.rgb_range = None;
            }
            if state.adaptive_sync == Some(NEUTRAL_ADAPTIVE_SYNC)
                && !capabilities.adaptive_sync.contains(&NEUTRAL_ADAPTIVE_SYNC)
            {
                state.adaptive_sync = None;
            }
        }
    }
}

/// What an output's extent on the canvas is, and so what its position
/// counts in: GNOME's `layout-mode` (Mutter's `DisplayConfig`), which every
/// other desktop has as the logical one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    /// Its mode's size, turned by its transform, divided by its scale.
    #[default]
    Logical,
    /// Its mode's size, turned by its transform, whatever its scale: the
    /// scale makes what it shows bigger, not the space it takes.
    Physical,
}

/// `logical` or `physical`.
impl fmt::Display for LayoutMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Logical => "logical",
            Self::Physical => "physical",
        })
    }
}

/// One monitor: its hardware facts, when known, and its settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputEntry {
    pub id: OutputId,
    /// `None` for a layout read back from a config file, which knows a
    /// monitor's name and settings but not its modes; the GUI fills it from
    /// the live snapshot by `id`.
    pub output: Option<Output>,
    pub state: OutputState,
}

impl OutputEntry {
    /// The connector this monitor is on: its hardware facts' connector, or
    /// the one its identity names. `None` when neither is known or it is
    /// empty.
    pub fn connector(&self) -> Option<&str> {
        self.output
            .as_ref()
            .map(|output| output.connector.as_str())
            .filter(|connector| !connector.is_empty())
            .or(match &self.id {
                OutputId::Connector(connector) if !connector.is_empty() => Some(connector),
                _ => None,
            })
    }

    /// The monitor's description: the one the backend reported, the one its
    /// identity holds, or rebuilt from its EDID identity as Hyprland builds
    /// it (`make model serial`, commas removed, trimmed). `None` when there
    /// is none, or it is blank.
    pub fn description(&self) -> Option<String> {
        let reported = self
            .output
            .as_ref()
            .map(|output| output.description.trim())
            .filter(|description| !description.is_empty());
        let description = match (reported, &self.id) {
            (Some(reported), _) => reported.to_owned(),
            (None, OutputId::Description(description)) => description.trim().to_owned(),
            (
                None,
                OutputId::Edid {
                    make,
                    model,
                    serial,
                },
            ) => format!("{make} {model} {serial}")
                .replace(',', "")
                .trim()
                .to_owned(),
            (None, OutputId::Connector(_)) => return None,
        };
        (!description.is_empty()).then_some(description)
    }
}

/// Hardware facts about a connected monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    /// `HDMI-A-1`, `DP-2`, `eDP-1`.
    pub connector: String,
    /// The human-readable name the backend reports.
    pub description: String,
    /// The monitor's make, model and serial as the backend reported them,
    /// each empty when it reported none. Unlike [`OutputId`], which keeps
    /// them only with a serial, these are kept for every monitor: sway names
    /// a monitor without a serial `Make Model Unknown` too.
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub serial: String,
    /// Width and height in millimetres, when the monitor reports them.
    pub physical_size_mm: Option<(u32, u32)>,
    /// The modes the monitor offers.
    pub modes: Vec<Mode>,
}

/// The colour presets an output can be given, by the names Hyprland's `cm`
/// rule takes (`NCMType::eCMType` in 0.57.2; each accepted by `eval`, CI run
/// 42784568478). Hyprland reports the one in force, and one the output
/// cannot do falls back (`edid`, `hdr`, `hdredid` and `auto` read back as
/// `srgb` on an output without an EDID).
pub const COLOUR_PRESETS: [&str; 9] = [
    "srgb", "wide", "edid", "hdr", "hdredid", "auto", "dcip3", "dp3", "adobe",
];

/// The bit depths an output can be given: Hyprland drives 10 bits per
/// channel for `bitdepth = 10`, and 8 for anything else (`bitdepth = 16`
/// read back as 8, CI run 42784568478).
pub const BIT_DEPTHS: [u8; 2] = [8, 10];

/// The colour preset that means nothing special: Hyprland's default for a
/// rule naming none (`NCMType::CM_SRGB`, 0.57.2's `MonitorRule.hpp`).
pub const NEUTRAL_COLOUR_PRESET: &str = "srgb";

/// The bit depth that means nothing special: Hyprland's default
/// (`m_enable10bit = false`).
pub const NEUTRAL_BIT_DEPTH: u8 = 8;

/// The adaptive sync that means nothing special: off, what wlroots and KDE
/// report for an output not set to it.
pub const NEUTRAL_ADAPTIVE_SYNC: AdaptiveSync = AdaptiveSync::Off;

/// The overscan that means nothing special: none.
pub const NEUTRAL_OVERSCAN: u8 = 0;

/// The RGB range that means nothing special: the desktop's own choice, KDE's
/// default (`rgb_range.automatic`) and GNOME's (`rgb-range` 1).
pub const NEUTRAL_RGB_RANGE: RgbRange = RgbRange::Automatic;

/// The most overscan an output can have: it is a percentage of the picture,
/// and KWin, the one desktop with overscan, takes no more
/// (`kde_output_configuration_v2_overscan` in KWin 6.8's
/// `src/wayland/outputmanagement_v2.cpp`).
pub const OVERSCAN_MAX: u8 = 100;

/// The settings of one monitor.
///
/// Fields will be added, so build one with `..Default::default()`. The
/// default is an enabled output at the origin, scale 1, untransformed, with
/// no mode chosen and no optional setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputState {
    pub enabled: bool,
    /// The mode it is set to; a custom mode when its output does not list it.
    pub mode: Option<Mode>,
    /// Horizontal position in layout (logical) coordinates.
    pub x: i32,
    /// Vertical position in layout (logical) coordinates.
    pub y: i32,
    pub scale: f64,
    pub transform: Transform,
    /// `None` when it is not known or not set: a backend that reports only
    /// whether adaptive sync is active right now cannot say which rule is in
    /// force, and a file may leave it to the desktop. Writers leave a `None`
    /// out rather than guess.
    pub adaptive_sync: Option<AdaptiveSync>,
    /// The output this one mirrors, if any.
    pub mirror_of: Option<OutputId>,
    pub primary: bool,
    /// Hyprland's colour management preset (`srgb`, `wide`, `hdr`, …).
    pub colour_preset: Option<String>,
    /// Bits per colour channel (Hyprland's `bitdepth`).
    pub bit_depth: Option<u8>,
    /// Overscan in percent (KDE), at most [`OVERSCAN_MAX`].
    pub overscan: Option<u8>,
    /// RGB range (KDE).
    pub rgb_range: Option<RgbRange>,
}

impl Default for OutputState {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: None,
            x: 0,
            y: 0,
            scale: 1.0,
            transform: Transform::Normal,
            adaptive_sync: None,
            mirror_of: None,
            primary: false,
            colour_preset: None,
            bit_depth: None,
            overscan: None,
            rgb_range: None,
        }
    }
}

impl OutputState {
    /// The output's size on the canvas, in layout coordinates: its mode's
    /// size, turned by its transform, divided by its scale. `None` without a
    /// mode, or with a scale that is not a positive number.
    ///
    /// Rounded to the nearest whole pixel. Each backend rounds a fractional
    /// size its own way (2560 at scale 1.75); recording those is open, and
    /// until then this is the one rule.
    pub fn logical_size(&self) -> Option<(u32, u32)> {
        let (width, height) = self.turned_size()?;
        let logical = |pixels: u32| {
            let size = (f64::from(pixels) / self.scale).round();
            // Whole and inside u32's range, checked here, so the cast is exact.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            (size <= f64::from(u32::MAX)).then_some(size as u32)
        };
        Some((logical(width)?, logical(height)?))
    }

    /// The output's size on the canvas in `layout_mode`: its
    /// [`logical_size`](Self::logical_size) in the logical mode, its mode's
    /// size turned by its transform in the physical one. `None` without a
    /// mode, or with a scale that is not a positive number, in either.
    pub fn size(&self, layout_mode: LayoutMode) -> Option<(u32, u32)> {
        match layout_mode {
            LayoutMode::Logical => self.logical_size(),
            LayoutMode::Physical => self.turned_size(),
        }
    }

    /// Its mode's size, turned by its transform. `None` without a mode, or
    /// with a scale that is not a positive number.
    fn turned_size(&self) -> Option<(u32, u32)> {
        let mode = self.mode.as_ref()?;
        if !is_valid_scale(self.scale) {
            return None;
        }
        Some(if self.transform.swaps_axes() {
            (mode.height, mode.width)
        } else {
            (mode.width, mode.height)
        })
    }
}

/// Variable refresh rate, one form for every desktop: wlroots' bool, KDE's
/// policy and Hyprland's integer `vrr` each map onto it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdaptiveSync {
    #[default]
    Off,
    On,
    /// The desktop decides (KDE's automatic policy, Hyprland's
    /// fullscreen-only value).
    Automatic,
}

impl AdaptiveSync {
    const ALL: [Self; 3] = [Self::Off, Self::On, Self::Automatic];
}

/// `off`, `on` or `automatic`.
impl fmt::Display for AdaptiveSync {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Automatic => "automatic",
        })
    }
}

/// The names [`Display`](fmt::Display) writes, and nothing else.
impl FromStr for AdaptiveSync {
    type Err = ParseNameError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_name("adaptive sync setting", &Self::ALL, text)
    }
}

/// KDE's RGB range setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbRange {
    Automatic,
    Full,
    Limited,
}

/// `automatic`, `full` or `limited`.
impl fmt::Display for RgbRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Automatic => "automatic",
            Self::Full => "full",
            Self::Limited => "limited",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AdaptiveSync,
        LayoutMode,
        OutputState,
    };
    use crate::{
        Layout,
        Mode,
        Transform,
    };

    fn state(transform: Transform, scale: f64) -> OutputState {
        OutputState {
            mode: Some(Mode::new(2560, 1440, 60_000)),
            transform,
            scale,
            ..OutputState::default()
        }
    }

    #[test]
    fn a_neutral_setting_the_backend_lacks_is_dropped_and_a_real_one_kept() {
        let entry = |state| crate::OutputEntry {
            id: crate::OutputId::Connector("DP-1".into()),
            output: None,
            state,
        };
        // Saved on Hyprland and on KDE, each at its desktop's neutral values.
        let neutral = OutputState {
            colour_preset: Some("srgb".into()),
            bit_depth: Some(8),
            overscan: Some(0),
            rgb_range: Some(super::RgbRange::Automatic),
            ..OutputState::default()
        };
        let mut layout = Layout {
            entries: vec![entry(neutral.clone())],
            ..Default::default()
        };
        // A backend with none of them (wlroots): all four go.
        layout.drop_neutral_unsupported(&crate::Capabilities::default());
        let state = &layout.entries[0].state;
        assert_eq!(
            (
                &state.colour_preset,
                state.bit_depth,
                state.overscan,
                state.rgb_range
            ),
            (&None, None, None, None)
        );
        // A backend that has them keeps them, neutral or not.
        let all = crate::Capabilities {
            colour_preset: true,
            bit_depth: true,
            overscan: true,
            rgb_range: true,
            ..crate::Capabilities::default()
        };
        let mut layout = Layout {
            entries: vec![entry(neutral.clone())],
            ..Default::default()
        };
        layout.drop_neutral_unsupported(&all);
        assert_eq!(layout.entries[0].state, neutral);
        // Adaptive sync off, from a sway or KDE profile, is neutral too on a
        // backend that takes none (GNOME); on one that takes it, it stays.
        let mut sync = Layout {
            entries: vec![entry(OutputState {
                adaptive_sync: Some(AdaptiveSync::Off),
                ..OutputState::default()
            })],
            ..Default::default()
        };
        sync.drop_neutral_unsupported(&crate::Capabilities::default());
        assert_eq!(sync.entries[0].state.adaptive_sync, None);
        let mut sync = Layout {
            entries: vec![entry(OutputState {
                adaptive_sync: Some(AdaptiveSync::Off),
                ..OutputState::default()
            })],
            ..Default::default()
        };
        sync.drop_neutral_unsupported(&crate::Capabilities {
            adaptive_sync: vec![AdaptiveSync::Off, AdaptiveSync::On],
            ..crate::Capabilities::default()
        });
        assert_eq!(sync.entries[0].state.adaptive_sync, Some(AdaptiveSync::Off));
        // A real request stays, for the backend to refuse.
        let asked = OutputState {
            colour_preset: Some("wide".into()),
            bit_depth: Some(10),
            overscan: Some(5),
            rgb_range: Some(super::RgbRange::Limited),
            ..OutputState::default()
        };
        let mut layout = Layout {
            entries: vec![entry(asked.clone())],
            ..Default::default()
        };
        layout.drop_neutral_unsupported(&crate::Capabilities::default());
        assert_eq!(layout.entries[0].state, asked);
    }

    #[test]
    fn the_logical_size_is_the_mode_turned_and_scaled() {
        assert_eq!(
            state(Transform::Normal, 1.0).logical_size(),
            Some((2560, 1440))
        );
        assert_eq!(
            state(Transform::Rotate90, 1.0).logical_size(),
            Some((1440, 2560))
        );
        assert_eq!(
            state(Transform::Flipped270, 2.0).logical_size(),
            Some((720, 1280))
        );
        assert_eq!(
            state(Transform::Rotate180, 1.25).logical_size(),
            Some((2048, 1152))
        );
    }

    #[test]
    fn a_fractional_logical_size_rounds_to_the_nearest_pixel() {
        // 2560 / 1.75 = 1462.86, 1440 / 1.75 = 822.86.
        assert_eq!(
            state(Transform::Normal, 1.75).logical_size(),
            Some((1463, 823))
        );
    }

    #[test]
    fn a_physical_size_is_the_mode_turned_whatever_the_scale() {
        assert_eq!(
            state(Transform::Rotate90, 2.0).size(LayoutMode::Physical),
            Some((1440, 2560))
        );
        assert_eq!(
            state(Transform::Normal, 2.0).size(LayoutMode::Logical),
            Some((1280, 720))
        );
        assert_eq!(
            state(Transform::Normal, 0.0).size(LayoutMode::Physical),
            None,
            "an unusable scale is unusable in either mode"
        );
        assert_eq!(OutputState::default().size(LayoutMode::Physical), None);
    }

    #[test]
    fn a_layout_is_sized_logically_unless_it_says_otherwise() {
        assert_eq!(Layout::default().layout_mode, None);
        assert_eq!(Layout::default().extent_mode(), LayoutMode::Logical);
        let physical = Layout {
            layout_mode: Some(LayoutMode::Physical),
            ..Layout::default()
        };
        assert_eq!(physical.extent_mode(), LayoutMode::Physical);
        assert_eq!(LayoutMode::Physical.to_string(), "physical");
    }

    #[test]
    fn no_mode_or_no_usable_scale_has_no_logical_size() {
        assert_eq!(OutputState::default().logical_size(), None);
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-12] {
            assert_eq!(
                state(Transform::Normal, scale).logical_size(),
                None,
                "scale {scale}"
            );
        }
    }

    #[test]
    fn the_default_state_is_an_enabled_untouched_output() {
        let state = OutputState::default();
        assert!(state.enabled);
        assert_eq!((state.x, state.y), (0, 0));
        assert!((state.scale - 1.0).abs() < f64::EPSILON);
        assert_eq!(state.transform, Transform::Normal);
        assert_eq!(state.adaptive_sync, None);
        assert!(state.mode.is_none() && state.mirror_of.is_none());
    }

    #[test]
    fn adaptive_sync_reads_back_its_own_names_only() {
        for sync in AdaptiveSync::ALL {
            assert_eq!(sync.to_string().parse(), Ok(sync));
        }
        for text in ["", "On", "true", "1", "auto"] {
            let error = text.parse::<AdaptiveSync>().unwrap_err().to_string();
            assert!(error.contains("off, on, automatic"), "{text:?}: {error}");
        }
    }
}
