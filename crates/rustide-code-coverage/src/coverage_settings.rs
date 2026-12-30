//! The settings of code coverage and their pages of the options window (COVERAGE-110, OPTCOVERAGE-001, OPTCOVERAGE-002).

use gpui::App;
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, Setting, SettingsRegistry, register_options_page,
};

use crate::coverage_line::LineKind;

/// Whether running tests takes coverage (COVERAGE-004).
pub(crate) const ENABLED: Setting<bool> =
    Setting { name: "code-coverage.enabled", default: true, description: "Whether code coverage is taken when tests run." };

/// Whether the editor shows any marks (COVERAGE-024).
pub(crate) const SHOW_IN_EDITOR: Setting<bool> =
    Setting { name: "code-coverage.show-in-editor", default: true, description: "Whether the editor marks which lines ran while the tests ran." };

/// Whether the indicator margin shows marks.
pub(crate) const SHOW_IN_MARGIN: Setting<bool> =
    Setting { name: "code-coverage.show-in-margin", default: true, description: "Whether the marks of code coverage are in the indicator margin." };

/// Whether the scroll bar shows marks.
pub(crate) const SHOW_IN_SCROLL_BAR: Setting<bool> =
    Setting { name: "code-coverage.show-in-scroll-bar", default: true, description: "Whether the marks of code coverage are in the scroll bar." };

/// Whether the indicator margin marks covered lines.
const MARGIN_COVERED: Setting<bool> =
    Setting { name: "code-coverage.margin-covered", default: true, description: "Whether the indicator margin marks lines that ran." };

/// Whether the indicator margin marks partially covered lines.
const MARGIN_PARTIALLY_COVERED: Setting<bool> =
    Setting { name: "code-coverage.margin-partially-covered", default: true, description: "Whether the indicator margin marks lines that ran in part." };

/// Whether the indicator margin marks uncovered lines.
const MARGIN_UNCOVERED: Setting<bool> =
    Setting { name: "code-coverage.margin-uncovered", default: true, description: "Whether the indicator margin marks lines that did not run." };

/// Whether the scroll bar marks covered lines.
const SCROLL_BAR_COVERED: Setting<bool> =
    Setting { name: "code-coverage.scroll-bar-covered", default: true, description: "Whether the scroll bar marks lines that ran." };

/// Whether the scroll bar marks partially covered lines.
const SCROLL_BAR_PARTIALLY_COVERED: Setting<bool> =
    Setting { name: "code-coverage.scroll-bar-partially-covered", default: true, description: "Whether the scroll bar marks lines that ran in part." };

/// Whether the scroll bar marks uncovered lines.
const SCROLL_BAR_UNCOVERED: Setting<bool> =
    Setting { name: "code-coverage.scroll-bar-uncovered", default: true, description: "Whether the scroll bar marks lines that did not run." };

/// Which kinds of lines are marked now, in one of the two places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShownKinds {
    /// Whether covered lines are.
    covered: bool,
    /// Whether partially covered lines are.
    partially_covered: bool,
    /// Whether uncovered lines are.
    uncovered: bool,
}

impl ShownKinds {
    /// Returns the kinds that the settings show in the indicator margin.
    pub(crate) fn in_margin(app: &App) -> Self {
        Self::of(app, &SHOW_IN_MARGIN, [&MARGIN_COVERED, &MARGIN_PARTIALLY_COVERED, &MARGIN_UNCOVERED])
    }

    /// Returns the kinds that the settings show in the scroll bar.
    pub(crate) fn in_scroll_bar(app: &App) -> Self {
        Self::of(app, &SHOW_IN_SCROLL_BAR, [&SCROLL_BAR_COVERED, &SCROLL_BAR_PARTIALLY_COVERED, &SCROLL_BAR_UNCOVERED])
    }

    /// Returns whether lines of the kind `kind` are marked.
    pub(crate) const fn has(self, kind: LineKind) -> bool {
        match kind {
            LineKind::Covered => self.covered,
            LineKind::PartiallyCovered => self.partially_covered,
            LineKind::Uncovered => self.uncovered,
        }
    }

    /// Returns the kinds that `kinds` show while `place` and the marks altogether are on.
    fn of(app: &App, place: &Setting<bool>, kinds: [&Setting<bool>; 3]) -> Self {
        let is_on = SettingsRegistry::get(app, &SHOW_IN_EDITOR) && SettingsRegistry::get(app, place);
        let [covered, partially_covered, uncovered] = kinds.map(|kind| is_on && SettingsRegistry::get(app, kind));
        Self { covered, partially_covered, uncovered }
    }
}

/// Registers the settings of stage 1 and their pages, with the rows of later stages as planned.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when a setting is registered already, and the error of [`register_options_page`].
pub(crate) fn register_coverage_settings(app: &mut App) -> Result<(), RegistrationError> {
    let settings = [
        &ENABLED,
        &SHOW_IN_EDITOR,
        &SHOW_IN_MARGIN,
        &MARGIN_COVERED,
        &MARGIN_PARTIALLY_COVERED,
        &MARGIN_UNCOVERED,
        &SHOW_IN_SCROLL_BAR,
        &SCROLL_BAR_COVERED,
        &SCROLL_BAR_PARTIALLY_COVERED,
        &SCROLL_BAR_UNCOVERED,
    ];
    for setting in settings {
        SettingsRegistry::register(app, setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    register_general_page(app)?;
    register_marks_page(app)
}

/// Registers the page Code Coverage > General (OPTCOVERAGE-001).
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
fn register_general_page(app: &mut App) -> Result<(), RegistrationError> {
    let group = |heading, items: Vec<OptionsSetting>| OptionsItem::Group {
        heading: Some(OptionsHeading::Text(heading)),
        items: items.into_iter().map(OptionsItem::Setting).collect(),
    };
    let contents = vec![
        group(
            "Runs",
            vec![
                OptionsSetting::check_box(&ENABLED, "Take code coverage when tests run").harmless_for_agents(),
                OptionsSetting::planned("Also when tests fail").depends_on(&ENABLED),
                OptionsSetting::planned_number("Only for runs with more tests than").depends_on(&ENABLED),
            ],
        ),
        group(
            "Files",
            vec![
                OptionsSetting::planned("Folder for results in the solution's folder:"),
                OptionsSetting::planned("Folder with another version of the collector:"),
            ],
        ),
        group("Window", vec![OptionsSetting::planned("Show the toolbar of the Code Coverage window")]),
    ];
    let entry = OptionsEntry {
        id: "code-coverage.general",
        name: "General",
        parent: Some("code-coverage"),
        place: Some(GroupPlace::new(100)),
        search_words: &["Tests", "Collector", "Coverage", "Results"],
    };
    register_options_page(app, OptionsPage { entry, contents })
}

/// Registers the page Code Coverage > Editor Marks (OPTCOVERAGE-002).
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
fn register_marks_page(app: &mut App) -> Result<(), RegistrationError> {
    let contents = vec![
        OptionsItem::Setting(OptionsSetting::check_box(&SHOW_IN_EDITOR, "Show coverage in the editor").harmless_for_agents()),
        OptionsItem::Setting(OptionsSetting::planned_choice("After an edit, find the code that is affected:").depends_on(&SHOW_IN_EDITOR)),
        OptionsItem::Setting(OptionsSetting::planned("In Razor files, mark only code written there").depends_on(&SHOW_IN_EDITOR)),
        place_group(&SHOW_IN_MARGIN, "Show in the indicator margin", [&MARGIN_COVERED, &MARGIN_PARTIALLY_COVERED, &MARGIN_UNCOVERED]),
        place_group(&SHOW_IN_SCROLL_BAR, "Show in the scroll bar", [&SCROLL_BAR_COVERED, &SCROLL_BAR_PARTIALLY_COVERED, &SCROLL_BAR_UNCOVERED]),
        OptionsItem::Group {
            heading: Some(OptionsHeading::CheckBox(OptionsSetting::planned("Color the lines"))),
            items: ["Covered lines", "Partially covered lines", "Uncovered lines"]
                .into_iter()
                .chain(LATER_KINDS)
                .map(|label| OptionsItem::Setting(OptionsSetting::planned(label)))
                .collect(),
        },
    ];
    let entry = OptionsEntry {
        id: "code-coverage.editor-marks",
        name: "Editor Marks",
        parent: Some("code-coverage"),
        place: Some(GroupPlace::new(200)),
        search_words: &["Covered", "Uncovered", "Margin", "Scroll bar", "Highlight"],
    };
    register_options_page(app, OptionsPage { entry, contents })
}

/// The labels of the kinds of lines that a later stage marks (COVERAGE-045).
const LATER_KINDS: [&str; 3] = ["Changed code", "New code", "Code that is not included"];

/// Returns the group for one of the two places, whose heading `label` switches `place` and whose rows switch `kinds`.
fn place_group(place: &Setting<bool>, label: &'static str, kinds: [&Setting<bool>; 3]) -> OptionsItem {
    let labels = ["Covered lines", "Partially covered lines", "Uncovered lines"];
    let rows = kinds.into_iter().zip(labels).map(|(kind, kind_label)| OptionsSetting::check_box(kind, kind_label).depends_on(place).harmless_for_agents());
    OptionsItem::Group {
        heading: Some(OptionsHeading::CheckBox(OptionsSetting::check_box(place, label).depends_on(&SHOW_IN_EDITOR).harmless_for_agents())),
        items: rows.chain(LATER_KINDS.map(OptionsSetting::planned)).map(OptionsItem::Setting).collect(),
    }
}
