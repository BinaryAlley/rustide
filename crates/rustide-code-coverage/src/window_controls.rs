//! The toolbar, the tabs and the controls above the lists of the window "Code Coverage", and the texts around them (COVERAGE-050 to COVERAGE-054,
//! COVERAGE-058, COVERAGE-070, COVERAGE-072).

use std::{iter, rc::Rc};

use gpui::{App, Entity, Window};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ListRows as _, MenuChoice, SettingsRegistry, TextField, ToolWindowTab, ToolbarButton, ToolbarButtonBounds, ToolbarDropDownBox, ToolbarItem,
    ToolbarSearchBox,
};

use crate::{
    coverage_columns::number_text,
    coverage_commands::{CLEAR, TOGGLE_MARKS},
    coverage_settings::SHOW_IN_EDITOR,
    coverage_view::CoverageView,
    risk_hotspots::{HotspotCount, HotspotLimits, HotspotRows},
    shown_view::ShownView,
    table_choices::CoverageGrouping,
    view_commands::{CHOOSE_ASSEMBLY, COLLAPSE_ALL, EXPAND_ALL, FILTER, FILTER_HOTSPOTS, GROUP_BY, OPEN_HOTSPOTS_FILE, OPEN_RESULTS_FILE, SET_COUNT, SET_VIEW},
};

/// What the list of assemblies shows for all of them.
const ALL_ASSEMBLIES: &str = "All assemblies";

/// A box above a list that opens a list of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxList {
    /// The groupings.
    Grouping,
    /// The assemblies of the hotspots.
    Assembly,
    /// How many hotspots are listed.
    Count,
}

impl BoxList {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Grouping => "grouping",
            Self::Assembly => "assembly",
            Self::Count => "count",
        }
    }
}

/// Where the boxes are drawn, so that their lists can hang from them.
#[derive(Debug, Default)]
pub(crate) struct WindowBoxes {
    /// The box of the groupings.
    grouping: ToolbarButtonBounds,
    /// The box of the assemblies.
    assembly: ToolbarButtonBounds,
    /// The box of the number of hotspots.
    count: ToolbarButtonBounds,
}

impl WindowBoxes {
    /// Returns where the box of `list` is.
    pub(crate) const fn bounds_of(&self, list: BoxList) -> &ToolbarButtonBounds {
        match list {
            BoxList::Grouping => &self.grouping,
            BoxList::Assembly => &self.assembly,
            BoxList::Count => &self.count,
        }
    }
}

/// Opens the list of a box in a window.
pub(crate) type OpenBox = Rc<dyn Fn(BoxList, &mut Window, &mut App)>;

/// What the controls need to be used in a window: where the boxes are, the two filter boxes, and what opens a list.
pub(crate) type UsedControls<'window> = (&'window WindowBoxes, [Entity<TextField>; 2], OpenBox);

/// Returns the toolbar of the window, from left to right (COVERAGE-052).
pub(crate) fn toolbar_items(app: &App) -> Vec<ToolbarItem> {
    let button = |command: CommandId, icon: &'static str, tooltip: &'static str| ToolbarButton::new(command, icon, tooltip);
    vec![
        ToolbarItem::Button(button(OPEN_RESULTS_FILE, "open-results-file", "Open Results File")),
        ToolbarItem::Button(button(OPEN_HOTSPOTS_FILE, "open-risk-hotspots-file", "Open Risk Hotspots File")),
        ToolbarItem::Button(button(TOGGLE_MARKS, "coverage-marks", "Toggle Coverage Marks").checked(SettingsRegistry::get(app, &SHOW_IN_EDITOR))),
        ToolbarItem::Button(button(CLEAR, "clear-coverage", "Clear Coverage Results")),
    ]
}

/// Returns the tabs of the views, of which `shown` is chosen (COVERAGE-050).
pub(crate) fn view_tabs(shown: ShownView) -> Vec<ToolWindowTab> {
    let tab = |view: ShownView| ToolWindowTab::new(SET_VIEW, view.label()).with_argument("view", view.name()).selected(view == shown);
    ShownView::ALL.map(tab).to_vec()
}

/// Returns the controls above the list of the chosen view of `view`. `opened` is the box whose list is open. `used` makes them work in a window; the state
/// does without. `assembly` is the one whose hotspots are listed, if whoever is told may know of it.
pub(crate) fn view_controls(
    view: &CoverageView,
    assembly: Option<&String>,
    metrics: &ThemeMetrics,
    opened: Option<BoxList>,
    used: Option<&UsedControls<'_>>,
) -> Vec<ToolbarItem> {
    let (choices, hotspots) = (view.choices(), view.hotspot_choices());
    let drop_down = |list: BoxList, command: CommandId, text: String, (label, name): (&'static str, &'static str), tooltip: &'static str| {
        let shown =
            ToolbarDropDownBox::new(command, text, tooltip, metrics.coverage_grouping_box_width).with_label(label, name).open_when(opened == Some(list));
        ToolbarItem::DropDownBox(match used {
            Some((boxes, _, open)) => {
                let opens = Rc::clone(open);
                shown.opening(Rc::clone(boxes.bounds_of(list)), move |window, app| opens(list, window, app))
            }
            None => shown,
        })
    };
    let search = |command: CommandId, placeholder: &'static str, pick: fn(&[Entity<TextField>; 2]) -> &Entity<TextField>| {
        let shown = ToolbarSearchBox::new(command, placeholder, metrics.coverage_filter_box_width).with_cross().in_its_place();
        ToolbarItem::SearchBox(match used {
            Some((_, fields, _)) => shown.with_field(pick(fields).clone()),
            None => shown,
        })
    };
    match view.shown() {
        ShownView::Coverage => vec![
            ToolbarItem::Button(ToolbarButton::new(COLLAPSE_ALL, "collapse-all-groups", "Collapse All")),
            ToolbarItem::Button(ToolbarButton::new(EXPAND_ALL, "expand-all-groups", "Expand All")),
            ToolbarItem::Separator,
            drop_down(BoxList::Grouping, GROUP_BY, choices.grouping.label(), ("Grouping:", "code-coverage-grouping"), "How the classes are grouped"),
            ToolbarItem::Separator,
            search(FILTER, "Filter classes", |[classes, _]| classes),
        ],
        ShownView::RiskHotspots => {
            let chosen = assembly.cloned().unwrap_or_else(|| ALL_ASSEMBLIES.to_owned());
            vec![
                drop_down(BoxList::Assembly, CHOOSE_ASSEMBLY, chosen, ("Assembly:", "code-coverage-assembly"), "Whose methods are listed"),
                drop_down(BoxList::Count, SET_COUNT, hotspots.count.label().to_owned(), ("Show:", "code-coverage-count"), "How many methods are listed"),
                ToolbarItem::Separator,
                search(FILTER_HOTSPOTS, "Filter methods", |[_, methods]| methods),
            ]
        }
        ShownView::Summary | ShownView::Log => Vec::new(),
    }
}

/// Returns what the open list of the box `list` of `view` has to choose from.
pub(crate) fn choices_of(view: &CoverageView, list: BoxList) -> Vec<MenuChoice> {
    let choice =
        |label: String, is_checked: bool, command: CommandId, arguments: CommandArguments| MenuChoice { label: label.into(), is_checked, command, arguments };
    let none = CommandArguments::default;
    match list {
        BoxList::Grouping => {
            let chosen = view.choices().grouping;
            let row = |grouping: CoverageGrouping| choice(grouping.label(), grouping == chosen, GROUP_BY, none().with("grouping", grouping.name()));
            CoverageGrouping::steps(view.table().deepest).map(row).collect()
        }
        BoxList::Assembly => {
            let chosen = view.hotspot_choices().assembly.as_ref();
            let row = |name: &String| choice(name.clone(), chosen == Some(name), CHOOSE_ASSEMBLY, none().with("assembly", name.clone()));
            let all = choice(ALL_ASSEMBLIES.to_owned(), chosen.is_none(), CHOOSE_ASSEMBLY, none());
            iter::once(all).chain(view.table().assemblies.iter().map(row)).collect()
        }
        BoxList::Count => {
            let chosen = view.hotspot_choices().count;
            let row = |count: HotspotCount| choice(count.label().to_owned(), count == chosen, SET_COUNT, none().with("count", count.name()));
            HotspotCount::ALL.map(row).to_vec()
        }
    }
}

/// Returns the text in place of the rows of the view `shown` of `view`, when it has results and nothing to list. While rows are being made there is none.
pub(crate) fn table_message(view: &CoverageView, shown: ShownView) -> Option<String> {
    if view.is_building() || view.run().is_none() {
        return None;
    }
    match shown {
        ShownView::Coverage => (view.table().rows.row_count() == 0).then(|| classes_message(&view.choices().filter, view.table().rows.hidden_count())),
        ShownView::RiskHotspots => hotspots_message(view.hotspots(), !view.hotspot_choices().filter.is_empty() || view.hotspot_choices().assembly.is_some()),
        ShownView::Summary | ShownView::Log => None,
    }
}

/// Returns what the table of classes says without a row, while it is filtered by `filter` and `hidden_count` classes are hidden.
pub(crate) fn classes_message(filter: &str, hidden_count: usize) -> String {
    if hidden_count > 0 {
        "Every class is hidden by the options for code coverage.".to_owned()
    } else if filter.is_empty() {
        "The results have no class.".to_owned()
    } else {
        "No class has this text in its name.".to_owned()
    }
}

/// Returns what the list of hotspots `rows` says when it is empty: that there are no measures, or no methods over the limits, which it names (COVERAGE-072).
/// `is_narrowed` says that a filter or an assembly leaves some out.
pub(crate) fn hotspots_message(rows: &HotspotRows, is_narrowed: bool) -> Option<String> {
    let HotspotLimits { cyclomatic, crap, npath } = rows.limits();
    if rows.row_count() > 0 {
        return None;
    }
    if !rows.has_measures() {
        return Some("The results do not say where branches begin, so nothing is known about how complex the methods are.".to_owned());
    }
    let limits = format!("Cyclomatic complexity: {cyclomatic}, crap score: {crap}, NPath complexity: {npath}.");
    let sentence = if is_narrowed { "None of the chosen methods is over a limit." } else { "No method is over a limit." };
    Some(format!("{sentence} {limits}"))
}

/// Returns the line below the views: why the last run gave no coverage, and what the chosen view does not show (COVERAGE-003, COVERAGE-058, COVERAGE-070).
pub(crate) fn notice(view: &CoverageView, app: &App) -> Option<String> {
    let failure = view.service().read(app).failure().map(|reason| format!("The last test run gave no code coverage. {reason}"));
    notice_of(failure, view.shown(), view.table().rows.hidden_count(), view.hotspots())
}

/// Returns the line for the view `shown`, with `failure` first, while `hidden_count` classes are hidden and `hotspots` are listed.
pub(crate) fn notice_of(failure: Option<String>, shown: ShownView, hidden_count: usize, hotspots: &HotspotRows) -> Option<String> {
    let count = |number: usize| number_text(u64::try_from(number).unwrap_or(u64::MAX));
    let left_out = match shown {
        ShownView::Coverage if hidden_count == 1 => Some("1 class is hidden by the options for code coverage.".to_owned()),
        ShownView::Coverage if hidden_count > 0 => Some(format!("{} classes are hidden by the options for code coverage.", count(hidden_count))),
        ShownView::RiskHotspots if hotspots.found_count() > hotspots.row_count() => {
            Some(format!("{} of {} methods over a limit are listed.", count(hotspots.row_count()), count(hotspots.found_count())))
        }
        ShownView::Coverage | ShownView::Summary | ShownView::RiskHotspots | ShownView::Log => None,
    };
    let sentences: Vec<String> = failure.into_iter().chain(left_out).collect();
    (!sentences.is_empty()).then(|| sentences.join(" "))
}

#[cfg(test)]
#[path = "../tests/unit/window_controls.rs"]
mod tests;
