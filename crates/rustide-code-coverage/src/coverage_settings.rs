//! The settings of code coverage and their pages of the options window (COVERAGE-110, OPTCOVERAGE-001, OPTCOVERAGE-002, OPTCOVERAGE-004).

use gpui::App;
use rustide_user_interface::{
    GroupPlace, OptionsChoice, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, Setting, SettingsRegistry,
    register_options_page,
};

use crate::{
    class_names::NamespaceDisplay, coverage_columns::COLUMNS_SETTING, coverage_line::LineKind, risk_hotspots::HotspotLimits, table_choices::HiddenKinds,
};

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

/// Whether the window leaves out what has no code that can run (COVERAGE-058).
const HIDE_NOT_COVERABLE: Setting<bool> = Setting {
    name: "code-coverage.hide-not-coverable",
    default: true,
    description: "Whether the Code Coverage window hides classes, namespaces and assemblies without a line that can run.",
};

/// Whether the window leaves out what is not covered at all.
const HIDE_UNCOVERED: Setting<bool> = Setting {
    name: "code-coverage.hide-uncovered",
    default: false,
    description: "Whether the Code Coverage window hides classes, namespaces and assemblies of which nothing ran.",
};

/// Whether the window leaves out what is fully covered.
const HIDE_FULLY_COVERED: Setting<bool> = Setting {
    name: "code-coverage.hide-fully-covered",
    default: false,
    description: "Whether the Code Coverage window hides classes, namespaces and assemblies of which everything ran.",
};

/// Whether classes are shown with their namespace (COVERAGE-059).
const TYPES_WITH_NAMESPACE: Setting<bool> =
    Setting { name: "code-coverage.types-with-namespace", default: true, description: "Whether the Code Coverage window shows classes with their namespace." };

/// How much of the namespace is shown (COVERAGE-059).
const NAMESPACE_DISPLAY: Setting<NamespaceDisplay> = Setting {
    name: "code-coverage.namespace-display",
    default: NamespaceDisplay::Always,
    description: "How much of its namespace the Code Coverage window shows before the name of a class.",
};

/// What the list of the options window calls the values of [`NAMESPACE_DISPLAY`].
const NAMESPACE_DISPLAY_NAMES: &[OptionsChoice] = &[
    OptionsChoice { value: "always", name: "Always in full" },
    OptionsChoice { value: "never", name: "Never" },
    OptionsChoice { value: "not-while-grouped", name: "Not while grouped by namespace" },
    OptionsChoice { value: "without-group", name: "Without the part the group shows" },
];

/// Whether the window has its toolbar (COVERAGE-052).
pub(crate) const SHOW_TOOLBAR: Setting<bool> =
    Setting { name: "code-coverage.show-toolbar", default: true, description: "Whether the Code Coverage window shows its toolbar." };

/// Above which cyclomatic complexity a method is a hotspot (COVERAGE-071).
const CYCLOMATIC_LIMIT: Setting<u32> = Setting {
    name: "code-coverage.cyclomatic-complexity-limit",
    default: 30,
    description: "Methods with a cyclomatic complexity above this are risk hotspots.",
};

/// Above which crap score a method is a hotspot (COVERAGE-071).
const CRAP_LIMIT: Setting<u32> =
    Setting { name: "code-coverage.crap-score-limit", default: 15, description: "Methods with a crap score above this are risk hotspots." };

/// Above which `NPath` complexity a method is a hotspot (COVERAGE-071).
const NPATH_LIMIT: Setting<u32> =
    Setting { name: "code-coverage.npath-complexity-limit", default: 200, description: "Methods with an NPath complexity above this are risk hotspots." };

/// Returns which classes the settings leave out of the table.
pub(crate) fn hidden_kinds(app: &App) -> HiddenKinds {
    HiddenKinds {
        not_coverable: SettingsRegistry::get(app, &HIDE_NOT_COVERABLE),
        uncovered: SettingsRegistry::get(app, &HIDE_UNCOVERED),
        fully_covered: SettingsRegistry::get(app, &HIDE_FULLY_COVERED),
    }
}

/// Returns how much of the namespace the settings show before the name of a class.
pub(crate) fn namespace_display(app: &App) -> NamespaceDisplay {
    if SettingsRegistry::get(app, &TYPES_WITH_NAMESPACE) { SettingsRegistry::get(app, &NAMESPACE_DISPLAY) } else { NamespaceDisplay::Never }
}

/// Returns the limits of the hotspots that are set.
pub(crate) fn hotspot_limits(app: &App) -> HotspotLimits {
    HotspotLimits {
        cyclomatic: SettingsRegistry::get(app, &CYCLOMATIC_LIMIT),
        crap: SettingsRegistry::get(app, &CRAP_LIMIT),
        npath: SettingsRegistry::get(app, &NPATH_LIMIT),
    }
}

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

/// Registers the settings and their pages, with the rows of later stages as planned.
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
        &HIDE_NOT_COVERABLE,
        &HIDE_UNCOVERED,
        &HIDE_FULLY_COVERED,
        &TYPES_WITH_NAMESPACE,
        &SHOW_TOOLBAR,
    ];
    let duplicate = |name| RegistrationError::DuplicateSetting { name };
    for setting in settings {
        SettingsRegistry::register(app, setting).map_err(duplicate)?;
    }
    for limit in [&CYCLOMATIC_LIMIT, &CRAP_LIMIT, &NPATH_LIMIT] {
        SettingsRegistry::register(app, limit).map_err(duplicate)?;
    }
    SettingsRegistry::register(app, &NAMESPACE_DISPLAY).map_err(duplicate)?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(duplicate)?;
    register_general_page(app)?;
    register_marks_page(app)?;
    register_report_page(app)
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
        group("Window", vec![OptionsSetting::check_box(&SHOW_TOOLBAR, "Show the toolbar of the Code Coverage window").harmless_for_agents()]),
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

/// Registers the page Code Coverage > Report (OPTCOVERAGE-004).
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
fn register_report_page(app: &mut App) -> Result<(), RegistrationError> {
    let group = |heading, items: Vec<OptionsSetting>| OptionsItem::Group {
        heading: Some(OptionsHeading::Text(heading)),
        items: items.into_iter().map(|item| OptionsItem::Setting(item.harmless_for_agents())).collect(),
    };
    let contents = vec![
        group(
            "List of classes",
            vec![
                OptionsSetting::check_box(&HIDE_NOT_COVERABLE, "Hide what has no code that can run"),
                OptionsSetting::check_box(&HIDE_UNCOVERED, "Hide what is not covered at all"),
                OptionsSetting::check_box(&HIDE_FULLY_COVERED, "Hide what is fully covered"),
                OptionsSetting::check_box(&TYPES_WITH_NAMESPACE, "Show classes with their namespace"),
                OptionsSetting::choice(&NAMESPACE_DISPLAY, "Namespace:", NAMESPACE_DISPLAY_NAMES).depends_on(&TYPES_WITH_NAMESPACE),
            ],
        ),
        group(
            "Risk hotspots",
            vec![
                OptionsSetting::number(&CYCLOMATIC_LIMIT, "Cyclomatic complexity above:"),
                OptionsSetting::number(&CRAP_LIMIT, "Crap score above:"),
                OptionsSetting::number(&NPATH_LIMIT, "NPath complexity above:"),
            ],
        ),
    ];
    let entry = OptionsEntry {
        id: "code-coverage.report",
        name: "Report",
        parent: Some("code-coverage"),
        place: Some(GroupPlace::new(400)),
        search_words: &["Classes", "Namespace", "Risk hotspots", "Complexity", "Crap score", "NPath"],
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
