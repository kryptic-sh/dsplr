//! Checking a `Layout` against what the active backend accepts, before
//! anything is tested or applied.

use std::collections::{
    HashMap,
    HashSet,
};
use std::fmt;

use crate::layout::{
    SCALE_EPSILON,
    is_valid_scale,
};
use crate::rect::Rect;
use crate::{
    AdaptiveSync,
    Capabilities,
    Layout,
    LayoutMode,
    Mode,
    OutputEntry,
    OutputId,
};

/// One thing wrong with a layout, naming the output and the setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The output it is about; `None` for the layout as a whole.
    pub output: Option<OutputId>,
    pub kind: ProblemKind,
    pub severity: Severity,
}

/// Whether a problem refuses the layout or only warns about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

/// The setting a problem is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Enabled,
    Identity,
    Mode,
    Scale,
    Position,
    MirrorOf,
    Primary,
    AdaptiveSync,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// No output is enabled.
    NoOutputEnabled,
    /// Two entries have the same identity.
    DuplicateOutput,
    /// An enabled output has no mode.
    NoMode,
    /// The mode is not one the output lists, and the backend takes no custom
    /// modes.
    ModeNotListed,
    /// The scale is not a positive number.
    InvalidScale,
    /// The mode lists its valid scales, and this is not one of them.
    ScaleNotForMode,
    /// A scale that is not a whole number, on a backend without fractional
    /// scaling.
    FractionalScale,
    /// Outputs with different scales, on a backend with one scale for all.
    ScalesDiffer,
    /// The output overlaps another.
    Overlap { with: OutputId },
    /// The output does not touch the others, so the pointer cannot reach it.
    Gap,
    /// A mirror, on a backend without mirroring.
    MirrorUnsupported,
    /// The mirrored output is not in the layout.
    MirrorSourceMissing,
    /// The mirrored output is disabled.
    MirrorSourceDisabled,
    /// The mirrored output is itself a mirror.
    MirrorOfMirror,
    /// The outputs do not start at the origin, on a backend that needs them
    /// to; the smallest x and y among them.
    NotAtOrigin { x: i32, y: i32 },
    /// An output that is on is primary after another one is: a desktop has
    /// one primary output.
    SecondPrimary,
    /// An adaptive sync setting the backend does not take
    /// (`Capabilities::adaptive_sync`).
    AdaptiveSyncUnsupported(AdaptiveSync),
}

impl ProblemKind {
    /// The setting the problem is about.
    pub const fn field(&self) -> Field {
        match self {
            Self::NoOutputEnabled => Field::Enabled,
            Self::DuplicateOutput => Field::Identity,
            Self::NoMode | Self::ModeNotListed => Field::Mode,
            Self::InvalidScale
            | Self::ScaleNotForMode
            | Self::FractionalScale
            | Self::ScalesDiffer => Field::Scale,
            Self::Overlap { .. } | Self::Gap | Self::NotAtOrigin { .. } => Field::Position,
            Self::MirrorUnsupported
            | Self::MirrorSourceMissing
            | Self::MirrorSourceDisabled
            | Self::MirrorOfMirror => Field::MirrorOf,
            Self::SecondPrimary => Field::Primary,
            Self::AdaptiveSyncUnsupported(_) => Field::AdaptiveSync,
        }
    }
}

impl Problem {
    pub const fn is_error(&self) -> bool {
        matches!(self.severity, Severity::Error)
    }

    fn error(output: &OutputId, kind: ProblemKind) -> Self {
        Self {
            output: Some(output.clone()),
            kind,
            severity: Severity::Error,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(output) = &self.output {
            write!(f, "{output}: ")?;
        }
        match &self.kind {
            ProblemKind::NoOutputEnabled => f.write_str("no output is enabled"),
            ProblemKind::DuplicateOutput => f.write_str("listed more than once"),
            ProblemKind::NoMode => f.write_str("enabled without a mode"),
            ProblemKind::ModeNotListed => f.write_str(
                "the mode is not one the output lists, and this desktop takes no custom modes",
            ),
            ProblemKind::InvalidScale => f.write_str("the scale is not a positive number"),
            ProblemKind::ScaleNotForMode => f.write_str("the scale is not one this mode supports"),
            ProblemKind::FractionalScale => {
                f.write_str("this desktop takes only whole-number scales")
            }
            ProblemKind::ScalesDiffer => {
                f.write_str("this desktop needs the same scale on every output")
            }
            ProblemKind::Overlap { with } => write!(f, "overlaps {with}"),
            ProblemKind::Gap => f.write_str("does not touch the other outputs"),
            ProblemKind::MirrorUnsupported => f.write_str("this desktop cannot mirror outputs"),
            ProblemKind::MirrorSourceMissing => {
                f.write_str("mirrors an output that is not connected")
            }
            ProblemKind::MirrorSourceDisabled => f.write_str("mirrors a disabled output"),
            ProblemKind::MirrorOfMirror => f.write_str("mirrors an output that is a mirror"),
            ProblemKind::SecondPrimary => {
                f.write_str("is primary as well as another output; a desktop has one")
            }
            ProblemKind::AdaptiveSyncUnsupported(asked) => {
                write!(f, "this desktop cannot set adaptive sync {asked}")
            }
            ProblemKind::NotAtOrigin { x, y } => write!(
                f,
                "this desktop needs the outputs to start at 0,0, and they start at {x},{y}"
            ),
        }
    }
}

impl Layout {
    /// Every problem with this layout on a backend with `capabilities`, in
    /// entry order, the layout-wide ones first. The layout is refused when
    /// any of them [`is_error`](Problem::is_error); warnings are shown and
    /// do not stop it.
    pub fn validate(&self, capabilities: &Capabilities) -> Vec<Problem> {
        let mut problems = Vec::new();
        if !self.entries.iter().any(|entry| entry.state.enabled) {
            problems.push(Problem {
                output: None,
                kind: ProblemKind::NoOutputEnabled,
                severity: Severity::Error,
            });
        }
        let mut seen = HashSet::new();
        for entry in &self.entries {
            if !seen.insert(&entry.id) {
                problems.push(Problem::error(&entry.id, ProblemKind::DuplicateOutput));
            }
        }
        let enabled: Vec<&OutputEntry> = self
            .entries
            .iter()
            .filter(|entry| entry.state.enabled)
            .collect();
        for entry in &enabled {
            check_mode_and_scale(entry, capabilities, &mut problems);
            if let Some(asked) = entry.state.adaptive_sync
                && !capabilities.adaptive_sync.contains(&asked)
            {
                problems.push(Problem::error(
                    &entry.id,
                    ProblemKind::AdaptiveSyncUnsupported(asked),
                ));
            }
        }
        if !capabilities.per_output_scale {
            check_one_scale(&enabled, &mut problems);
        }
        self.check_mirrors(capabilities, &mut problems);
        // An output that is off is no desktop's primary, whatever it says.
        for entry in enabled.iter().filter(|entry| entry.state.primary).skip(1) {
            problems.push(Problem::error(&entry.id, ProblemKind::SecondPrimary));
        }
        if capabilities.origin_required
            && let Some((x, y)) = self.placed_min()
            && (x, y) != (0, 0)
        {
            problems.push(Problem {
                output: None,
                kind: ProblemKind::NotAtOrigin { x, y },
                severity: Severity::Error,
            });
        }
        check_placement(&enabled, self.extent_mode(), capabilities, &mut problems);
        problems
    }

    fn check_mirrors(&self, capabilities: &Capabilities, problems: &mut Vec<Problem>) {
        let by_id: HashMap<&OutputId, &OutputEntry> = self
            .entries
            .iter()
            .map(|entry| (&entry.id, entry))
            .collect();
        for entry in self.entries.iter().filter(|entry| entry.state.enabled) {
            let Some(source) = &entry.state.mirror_of else {
                continue;
            };
            let kind = if !capabilities.mirroring {
                ProblemKind::MirrorUnsupported
            } else {
                match by_id.get(source) {
                    None => ProblemKind::MirrorSourceMissing,
                    Some(source) if !source.state.enabled => ProblemKind::MirrorSourceDisabled,
                    Some(source) if source.state.mirror_of.is_some() => ProblemKind::MirrorOfMirror,
                    Some(_) => continue,
                }
            };
            problems.push(Problem::error(&entry.id, kind));
        }
    }
}

fn check_mode_and_scale(
    entry: &OutputEntry,
    capabilities: &Capabilities,
    problems: &mut Vec<Problem>,
) {
    let state = &entry.state;
    let Some(mode) = &state.mode else {
        problems.push(Problem::error(&entry.id, ProblemKind::NoMode));
        return;
    };
    // Without hardware facts (a layout read from a file) there is no list to
    // check the mode against; it is checked once matched to a live output.
    let listed: Option<&Mode> = entry
        .output
        .as_ref()
        .and_then(|output| output.modes.iter().find(|listed| listed.matches(mode)));
    let has_list = entry
        .output
        .as_ref()
        .is_some_and(|output| !output.modes.is_empty());
    if has_list && listed.is_none() && !capabilities.custom_modes {
        problems.push(Problem::error(&entry.id, ProblemKind::ModeNotListed));
    }

    if !is_valid_scale(state.scale) {
        problems.push(Problem::error(&entry.id, ProblemKind::InvalidScale));
        return;
    }
    if !capabilities.fractional_scale && state.scale.fract().abs() > SCALE_EPSILON {
        problems.push(Problem::error(&entry.id, ProblemKind::FractionalScale));
    }
    let scales = listed.map_or(&mode.scales, |listed| &listed.scales);
    if !scales.is_empty()
        && !scales
            .iter()
            .any(|scale| (scale - state.scale).abs() < SCALE_EPSILON)
    {
        problems.push(Problem::error(&entry.id, ProblemKind::ScaleNotForMode));
    }
}

/// On a backend with one scale for every output, each enabled output whose
/// scale differs from the first enabled output's.
fn check_one_scale(enabled: &[&OutputEntry], problems: &mut Vec<Problem>) {
    let Some(first) = enabled.first() else {
        return;
    };
    for entry in &enabled[1..] {
        if (entry.state.scale - first.state.scale).abs() >= SCALE_EPSILON {
            problems.push(Problem::error(&entry.id, ProblemKind::ScalesDiffer));
        }
    }
}

/// Overlaps and gaps between the enabled outputs that are not mirrors and
/// have a size. Each overlap is reported once, on the later output. Gaps are
/// reported on every output outside the largest group connected edge to edge
/// (the group holding the first output when groups tie), so an output moved
/// away from the rest is the one marked, not the rest.
fn check_placement(
    enabled: &[&OutputEntry],
    layout_mode: LayoutMode,
    capabilities: &Capabilities,
    problems: &mut Vec<Problem>,
) {
    let placed: Vec<(&OutputEntry, Rect)> = enabled
        .iter()
        .filter(|entry| entry.state.mirror_of.is_none())
        .filter_map(|entry| Some((*entry, Rect::of(entry, layout_mode)?)))
        .collect();
    for (i, (entry, rect)) in placed.iter().enumerate() {
        for (earlier, earlier_rect) in &placed[..i] {
            if rect.overlaps(*earlier_rect) {
                problems.push(Problem::error(
                    &entry.id,
                    ProblemKind::Overlap {
                        with: earlier.id.clone(),
                    },
                ));
            }
        }
    }

    if placed.len() < 2 {
        return;
    }
    // Each output's group: overlapping outputs count as connected, since the
    // overlap is already reported, and a second problem for the same pair
    // would only repeat it.
    let mut group = vec![None; placed.len()];
    let mut sizes = Vec::new();
    for start in 0..placed.len() {
        if group[start].is_some() {
            continue;
        }
        let id = sizes.len();
        group[start] = Some(id);
        let mut size = 1;
        let mut queue = vec![start];
        while let Some(i) = queue.pop() {
            for j in 0..placed.len() {
                let (a, b) = (placed[i].1, placed[j].1);
                if group[j].is_none() && (a.touches(b) || a.overlaps(b)) {
                    group[j] = Some(id);
                    size += 1;
                    queue.push(j);
                }
            }
        }
        sizes.push(size);
    }
    // The largest group; among equals the first found, which holds the
    // first output.
    let main = (0..sizes.len())
        .rev()
        .max_by_key(|&id| sizes[id])
        .expect("at least one group");
    let reached = group.iter().map(|&id| id == Some(main));
    let severity = if capabilities.gaps_allowed {
        Severity::Warning
    } else {
        Severity::Error
    };
    for ((entry, _), reached) in placed.iter().zip(reached) {
        if !reached {
            problems.push(Problem {
                output: Some(entry.id.clone()),
                kind: ProblemKind::Gap,
                severity,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Field,
        Problem,
        ProblemKind,
        Severity,
    };
    use crate::{
        AdaptiveSync,
        Capabilities,
        Layout,
        LayoutMode,
        Mode,
        Output,
        OutputEntry,
        OutputId,
        OutputState,
    };

    fn id(name: &str) -> OutputId {
        OutputId::Connector(name.into())
    }

    /// An output offering 1920x1080@60 and 2560x1440@144, set to the first.
    fn monitor(name: &str, x: i32, y: i32) -> OutputEntry {
        let mode = Mode::new(1920, 1080, 60_000);
        OutputEntry {
            id: id(name),
            output: Some(Output {
                connector: name.into(),
                description: String::new(),
                physical_size_mm: None,
                make: String::new(),
                model: String::new(),
                serial: String::new(),
                modes: vec![mode.clone(), Mode::new(2560, 1440, 144_000)],
            }),
            state: OutputState {
                mode: Some(mode),
                x,
                y,
                ..OutputState::default()
            },
        }
    }

    /// A backend that accepts anything optional, so a test sees only the
    /// problem it sets up.
    fn permissive() -> Capabilities {
        Capabilities {
            custom_modes: true,
            mirroring: true,
            fractional_scale: true,
            per_output_scale: true,
            gaps_allowed: true,
            ..Capabilities::default()
        }
    }

    fn kinds(layout: &Layout, capabilities: &Capabilities) -> Vec<(Option<OutputId>, ProblemKind)> {
        layout
            .validate(capabilities)
            .into_iter()
            .map(|problem| (problem.output, problem.kind))
            .collect()
    }

    fn layout(entries: Vec<OutputEntry>) -> Layout {
        Layout {
            entries,
            ..Default::default()
        }
    }

    #[test]
    fn two_monitors_side_by_side_are_valid_even_on_the_strictest_backend() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-2", 1920, 0)]);
        assert_eq!(layout.validate(&Capabilities::default()), []);
    }

    #[test]
    fn a_layout_with_nothing_enabled_is_refused() {
        let mut only = monitor("DP-1", 0, 0);
        only.state.enabled = false;
        let problems = layout(vec![only]).validate(&permissive());
        assert_eq!(
            problems,
            [Problem {
                output: None,
                kind: ProblemKind::NoOutputEnabled,
                severity: Severity::Error,
            }]
        );
        assert_eq!(problems[0].kind.field(), Field::Enabled);
    }

    #[test]
    fn the_same_output_twice_is_refused() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-1", 1920, 0)]);
        assert_eq!(
            kinds(&layout, &permissive()),
            [(Some(id("DP-1")), ProblemKind::DuplicateOutput)]
        );
    }

    #[test]
    fn an_enabled_output_needs_a_mode() {
        let mut entry = monitor("DP-1", 0, 0);
        entry.state.mode = None;
        assert_eq!(
            kinds(&layout(vec![entry]), &permissive()),
            [(Some(id("DP-1")), ProblemKind::NoMode)]
        );
    }

    #[test]
    fn an_unlisted_mode_needs_custom_mode_support() {
        let mut entry = monitor("DP-1", 0, 0);
        entry.state.mode = Some(Mode::new(1920, 1080, 75_000));
        let layout = layout(vec![entry]);
        assert_eq!(
            kinds(&layout, &Capabilities::default()),
            [(Some(id("DP-1")), ProblemKind::ModeNotListed)]
        );
        assert_eq!(kinds(&layout, &permissive()), []);
    }

    #[test]
    fn a_mode_matches_its_listed_mode_within_the_refresh_tolerance() {
        let mut entry = monitor("DP-1", 0, 0);
        entry.state.mode = Some(Mode::new(2560, 1440, 143_996));
        assert_eq!(kinds(&layout(vec![entry]), &Capabilities::default()), []);
    }

    #[test]
    fn a_mode_read_from_a_file_is_not_checked_against_a_list_it_lacks() {
        let mut entry = monitor("DP-1", 0, 0);
        entry.output = None;
        entry.state.mode = Some(Mode::new(1234, 567, 89_000));
        assert_eq!(kinds(&layout(vec![entry]), &Capabilities::default()), []);
    }

    #[test]
    fn scales_must_be_positive_numbers() {
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut entry = monitor("DP-1", 0, 0);
            entry.state.scale = scale;
            assert_eq!(
                kinds(&layout(vec![entry]), &permissive()),
                [(Some(id("DP-1")), ProblemKind::InvalidScale)],
                "scale {scale}"
            );
        }
    }

    #[test]
    fn a_fractional_scale_needs_fractional_scaling() {
        let mut entry = monitor("DP-1", 0, 0);
        entry.state.scale = 1.5;
        let layout = layout(vec![entry]);
        assert_eq!(
            kinds(&layout, &Capabilities::default()),
            [(Some(id("DP-1")), ProblemKind::FractionalScale)]
        );
        assert_eq!(kinds(&layout, &permissive()), []);
    }

    #[test]
    fn a_mode_that_lists_its_scales_accepts_only_those() {
        let mut entry = monitor("DP-1", 0, 0);
        let output = entry.output.as_mut().unwrap();
        output.modes[0].scales = vec![1.0, 1.25];
        entry.state.scale = 1.25;
        assert_eq!(kinds(&layout(vec![entry.clone()]), &permissive()), []);
        entry.state.scale = 1.5;
        assert_eq!(
            kinds(&layout(vec![entry]), &permissive()),
            [(Some(id("DP-1")), ProblemKind::ScaleNotForMode)]
        );
    }

    #[test]
    fn one_scale_for_all_refuses_outputs_that_differ() {
        let mut second = monitor("DP-2", 1920, 0);
        second.state.scale = 2.0;
        let layout = layout(vec![monitor("DP-1", 0, 0), second]);
        let capabilities = Capabilities {
            per_output_scale: false,
            ..permissive()
        };
        assert_eq!(
            kinds(&layout, &capabilities),
            [(Some(id("DP-2")), ProblemKind::ScalesDiffer)]
        );
        assert_eq!(kinds(&layout, &permissive()), []);
    }

    #[test]
    fn an_overlap_is_reported_once_on_the_later_output() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-2", 1919, 0)]);
        assert_eq!(
            kinds(&layout, &permissive()),
            [(Some(id("DP-2")), ProblemKind::Overlap { with: id("DP-1") })]
        );
    }

    #[test]
    fn rotation_and_scale_set_the_size_that_overlaps() {
        // 1920x1080 turned a quarter is 1080 wide; at scale 2 it is 540.
        let mut turned = monitor("DP-1", 0, 0);
        turned.state.transform = crate::Transform::Rotate90;
        turned.state.scale = 2.0;
        let beside = monitor("DP-2", 540, 0);
        assert_eq!(
            kinds(&layout(vec![turned.clone(), beside]), &permissive()),
            []
        );
        let overlapping = monitor("DP-2", 539, 0);
        assert_eq!(
            kinds(&layout(vec![turned, overlapping]), &permissive()),
            [(Some(id("DP-2")), ProblemKind::Overlap { with: id("DP-1") })]
        );
    }

    #[test]
    fn a_gap_is_an_error_unless_the_backend_allows_gaps() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-2", 1921, 0)]);
        let problems = layout.validate(&Capabilities::default());
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].kind, ProblemKind::Gap);
        assert!(problems[0].is_error());
        let problems = layout.validate(&permissive());
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warning);
    }

    #[test]
    fn outputs_are_placed_by_their_size_in_the_layout_s_mode() {
        let scaled = |name: &str, x: i32| {
            let mut entry = monitor(name, x, 0);
            entry.state.scale = 2.0;
            entry
        };
        // At scale 2 a 1920 wide output is 960 wide in the logical mode, and
        // still 1920 in the physical one.
        let mut layout = layout(vec![scaled("DP-1", 0), scaled("DP-2", 960)]);
        assert_eq!(kinds(&layout, &permissive()), []);
        layout.layout_mode = Some(LayoutMode::Physical);
        assert_eq!(
            kinds(&layout, &permissive()),
            [(Some(id("DP-2")), ProblemKind::Overlap { with: id("DP-1") })]
        );
        layout.entries[1].state.x = 1920;
        assert_eq!(kinds(&layout, &permissive()), []);
    }

    #[test]
    fn a_layout_away_from_the_origin_is_refused_where_the_backend_needs_it() {
        let layout = layout(vec![monitor("DP-1", 10, 5), monitor("DP-2", 1930, 5)]);
        assert_eq!(kinds(&layout, &permissive()), []);
        let origin = Capabilities {
            origin_required: true,
            ..permissive()
        };
        let problems = layout.validate(&origin);
        assert_eq!(
            problems,
            [Problem {
                output: None,
                kind: ProblemKind::NotAtOrigin { x: 10, y: 5 },
                severity: Severity::Error,
            }]
        );
        assert_eq!(problems[0].kind.field(), Field::Position);
        let mut at_origin = layout;
        at_origin.normalise().expect("in range");
        assert_eq!(kinds(&at_origin, &origin), []);
    }

    #[test]
    fn touching_only_at_a_corner_is_a_gap() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-2", 1920, 1080)]);
        assert_eq!(
            kinds(&layout, &permissive()),
            [(Some(id("DP-2")), ProblemKind::Gap)]
        );
    }

    #[test]
    fn two_islands_are_a_gap_even_though_each_output_touches_another() {
        let layout = layout(vec![
            monitor("DP-1", 0, 0),
            monitor("DP-2", 1920, 0),
            monitor("DP-3", 5000, 0),
            monitor("DP-4", 6920, 0),
        ]);
        assert_eq!(
            kinds(&layout, &permissive()),
            [
                (Some(id("DP-3")), ProblemKind::Gap),
                (Some(id("DP-4")), ProblemKind::Gap),
            ]
        );
    }

    #[test]
    fn the_output_dragged_away_is_the_one_marked_not_the_rest() {
        // DP-1 moved off the row DP-2 and DP-3 still make.
        let layout = layout(vec![
            monitor("DP-1", -5000, 0),
            monitor("DP-2", 0, 0),
            monitor("DP-3", 1920, 0),
        ]);
        assert_eq!(
            kinds(&layout, &permissive()),
            [(Some(id("DP-1")), ProblemKind::Gap)]
        );
        // Three apart: the largest group is one output each, and the first's
        // wins the tie.
        let layout = layout_of_three_apart();
        assert_eq!(
            kinds(&layout, &permissive()),
            [
                (Some(id("DP-2")), ProblemKind::Gap),
                (Some(id("DP-3")), ProblemKind::Gap),
            ]
        );
    }

    fn layout_of_three_apart() -> Layout {
        layout(vec![
            monitor("DP-1", 0, 0),
            monitor("DP-2", 5000, 0),
            monitor("DP-3", 10_000, 0),
        ])
    }

    #[test]
    fn a_stacked_layout_is_connected() {
        let layout = layout(vec![monitor("DP-1", 0, 0), monitor("DP-2", 500, 1080)]);
        assert_eq!(kinds(&layout, &Capabilities::default()), []);
    }

    #[test]
    fn a_second_primary_output_is_refused_and_one_that_is_off_does_not_count() {
        let primary = |name: &str, x| {
            let mut entry = monitor(name, x, 0);
            entry.state.primary = true;
            entry
        };
        let two = layout(vec![primary("DP-1", 0), primary("DP-2", 1920)]);
        assert_eq!(
            kinds(&two, &permissive()),
            [(Some(id("DP-2")), ProblemKind::SecondPrimary)]
        );
        assert_eq!(ProblemKind::SecondPrimary.field(), Field::Primary);
        let mut off = primary("DP-2", 1920);
        off.state.enabled = false;
        let one = layout(vec![primary("DP-1", 0), off]);
        assert_eq!(kinds(&one, &permissive()), []);
    }

    #[test]
    fn adaptive_sync_the_backend_does_not_take_is_refused() {
        let mut automatic = monitor("DP-1", 0, 0);
        automatic.state.adaptive_sync = Some(AdaptiveSync::Automatic);
        let layout = layout(vec![automatic]);
        let wlr = Capabilities {
            adaptive_sync: vec![AdaptiveSync::Off, AdaptiveSync::On],
            ..permissive()
        };
        let problems = layout.validate(&wlr);
        assert_eq!(
            kinds(&layout, &wlr),
            [(
                Some(id("DP-1")),
                ProblemKind::AdaptiveSyncUnsupported(AdaptiveSync::Automatic)
            )]
        );
        assert!(problems[0].is_error());
        assert_eq!(problems[0].kind.field(), Field::AdaptiveSync);
        assert_eq!(
            problems[0].to_string(),
            "DP-1: this desktop cannot set adaptive sync automatic"
        );
        // Not known says nothing; an output that is off is not checked.
        let mut unknown = layout.clone();
        unknown.entries[0].state.adaptive_sync = None;
        assert_eq!(kinds(&unknown, &wlr), []);
        let mut off = layout;
        off.entries[0].state.enabled = false;
        off.entries.push(monitor("DP-2", 0, 0));
        assert_eq!(kinds(&off, &wlr), []);
    }

    #[test]
    fn mirrors_are_neither_placed_nor_gaps() {
        let mut mirror = monitor("HDMI-A-1", 9000, 9000);
        mirror.state.mirror_of = Some(id("DP-1"));
        let layout = layout(vec![monitor("DP-1", 0, 0), mirror]);
        assert_eq!(kinds(&layout, &permissive()), []);
    }

    #[test]
    fn a_mirror_needs_mirroring_and_a_live_unmirrored_source() {
        let mirror_of = |source: &str| {
            let mut mirror = monitor("HDMI-A-1", 0, 0);
            mirror.state.mirror_of = Some(id(source));
            mirror
        };
        let unsupported = layout(vec![monitor("DP-1", 0, 0), mirror_of("DP-1")]);
        assert_eq!(
            kinds(&unsupported, &Capabilities::default()),
            [(Some(id("HDMI-A-1")), ProblemKind::MirrorUnsupported)]
        );

        let missing = layout(vec![monitor("DP-1", 0, 0), mirror_of("DP-9")]);
        assert_eq!(
            kinds(&missing, &permissive()),
            [(Some(id("HDMI-A-1")), ProblemKind::MirrorSourceMissing)]
        );

        let mut disabled_source = monitor("DP-2", 0, 0);
        disabled_source.state.enabled = false;
        let disabled = layout(vec![
            monitor("DP-1", 0, 0),
            disabled_source,
            mirror_of("DP-2"),
        ]);
        assert_eq!(
            kinds(&disabled, &permissive()),
            [(Some(id("HDMI-A-1")), ProblemKind::MirrorSourceDisabled)]
        );

        let mut source_mirror = monitor("DP-2", 0, 0);
        source_mirror.state.mirror_of = Some(id("DP-1"));
        let chained = layout(vec![
            monitor("DP-1", 0, 0),
            source_mirror,
            mirror_of("DP-2"),
        ]);
        assert_eq!(
            kinds(&chained, &permissive()),
            [(Some(id("HDMI-A-1")), ProblemKind::MirrorOfMirror)]
        );
    }

    #[test]
    fn a_problem_reads_as_its_output_and_what_is_wrong() {
        let problem = Problem {
            output: Some(id("DP-2")),
            kind: ProblemKind::Overlap { with: id("DP-1") },
            severity: Severity::Error,
        };
        assert_eq!(problem.to_string(), "DP-2: overlaps DP-1");
    }
}
