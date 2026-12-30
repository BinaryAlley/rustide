//! The state `code-coverage.window` (COVERAGE-121).

use std::ops::Range;

use gpui::App;
use rustide_user_interface::{ActiveTheme, ListRows, ListSelection, RowExpansion, SettingsRegistry, tool_window_tabs_state, toolbar_state};
use serde_json::{Value, json};

use crate::{
    coverage_columns::name_text,
    coverage_rows::CoverageRow,
    coverage_settings::SHOW_TOOLBAR,
    coverage_states::{hotspot_state, numbers_state},
    coverage_view::{CoverageView, ToldViews},
    coverage_window::{BEGINNING, BEGINNING_LINK, CoverageWindow, SHOW_TESTS},
    shown_view::ShownView,
    summary_rows::SummaryRows,
    table_choices::CoverageGrouping,
    window_controls::{BoxList, classes_message, hotspots_message, notice_of, toolbar_items, view_controls, view_tabs},
};

/// How many rows are given at most.
const MOST_ROWS: usize = 200;

/// Returns the state of `window`, which is on the screen when `is_shown` says so. An agent gets nothing about classes that it may not know of.
pub(crate) fn window_state(window: &CoverageWindow, is_shown: bool, app: &App) -> Value {
    let view = window.view.read(app);
    let (service, shown, told) = (view.service().read(app), view.shown(), view.told(app));
    let has_toolbar = SettingsRegistry::get(app, &SHOW_TOOLBAR);
    let failure = service.failure().map(|reason| format!("The last test run gave no code coverage. {reason}"));
    let controls = view_controls(view, told.as_ref().and_then(|known| told_assembly(view, known)), &ActiveTheme::of(app).metrics, window.opened_box(), None);
    let line =
        told.as_ref().map_or_else(|| failure.clone(), |known| notice_of(failure.clone(), shown, known.views.table.rows.hidden_count(), &known.views.hotspots));
    let content = match (&told, shown) {
        (Some(known), ShownView::Coverage) => Some(classes_state(window, view, known, app)),
        (Some(known), ShownView::RiskHotspots) => Some(hotspots_state(window, view, known, app)),
        (Some(known), ShownView::Summary) => {
            let rows = SummaryRows::new(&known.run, known.views.table.totals);
            Some(json!({ "rows": rows.rows().iter().map(|(name, value)| json!({ "name": name, "value": value })).collect::<Vec<Value>>() }))
        }
        (_, ShownView::Log) => Some(json!({ "output": "Code Coverage", "lineCount": service.output().map_or(0, |output| output.snapshot().line_count()) })),
        (None, ShownView::Coverage | ShownView::Summary | ShownView::RiskHotspots) => None,
    };
    let beginning = json!({ "text": BEGINNING, "link": BEGINNING_LINK, "command": SHOW_TESTS.as_str() });
    json!({
        "isShown": is_shown,
        "toolbar": has_toolbar.then(|| toolbar_state(&toolbar_items(app), app)),
        "isRunning": service.is_running(),
        "views": tool_window_tabs_state(&view_tabs(shown), app),
        "view": shown.name(),
        "controls": told.as_ref().map(|_| toolbar_state(&controls, app)),
        "openList": window.opened_box().map(BoxList::name),
        "beginning": (content.is_none()).then_some(beginning),
        "content": content,
        "notice": line,
        "isUpdating": view.is_building(),
    })
}

/// Returns the table of classes as `known` tells it.
fn classes_state(window: &CoverageWindow, view: &CoverageView, known: &ToldViews, app: &App) -> Value {
    let (list, table, choices) = (window.lists.classes.read(app), &known.views.table, view.choices());
    let given = given_rows(&table.rows, view.selection());
    let rows = given.clone().filter_map(|position| table.rows.row(position)).map(|row| row_state(row, view.selection().contains(row.key)));
    json!({
        "grouping": choices.grouping.name(),
        "groupings": CoverageGrouping::steps(table.deepest).map(|step| json!({ "name": step.name(), "label": step.label() })).collect::<Vec<Value>>(),
        "filter": choices.filter,
        "sorting": { "column": choices.sorting.column, "direction": choices.sorting.direction.name() },
        "columns": list.columns_state(),
        "columnWidths": list.column_widths_state(app),
        "hiddenClassCount": table.rows.hidden_count(),
        "rows": rows.collect::<Vec<Value>>(),
        "rowCount": table.rows.row_count(),
        "firstRow": given.start,
        "message": (table.rows.row_count() == 0).then(|| classes_message(&choices.filter, table.rows.hidden_count())),
    })
}

/// Returns `row` as the table shows it, with what the commands call it.
fn row_state(row: &CoverageRow, is_selected: bool) -> Value {
    json!({
        "kind": if row.class.is_some() { "class" } else { "group" },
        "text": name_text(row),
        "level": row.level,
        "assembly": (!row.group.assembly.is_empty()).then_some(&row.group.assembly),
        "namespace": row.group.namespace,
        "class": row.class,
        "isExpanded": row.class.is_none().then_some(row.expansion == RowExpansion::Expanded),
        "isSelected": is_selected,
        "isFileChanged": row.is_file_changed,
        "numbers": numbers_state(row.numbers),
    })
}

/// Returns the assembly whose hotspots the user has chosen to list, if `known` tells of it.
fn told_assembly<'view>(view: &'view CoverageView, known: &ToldViews) -> Option<&'view String> {
    view.hotspot_choices().assembly.as_ref().filter(|name| known.views.table.assemblies.contains(name))
}

/// Returns the list of hotspots as `known` tells it.
fn hotspots_state(window: &CoverageWindow, view: &CoverageView, known: &ToldViews, app: &App) -> Value {
    let (list, hotspots, choices) = (window.lists.hotspots.read(app), &known.views.hotspots, view.hotspot_choices());
    let given = given_rows(hotspots, view.hotspot_selection());
    let assembly = told_assembly(view, known);
    let rows = given.clone().filter_map(|position| hotspots.hotspots().get(position)).map(|hotspot| {
        let mut state = hotspot_state(hotspot, hotspots.limits());
        if let Some(fields) = state.as_object_mut() {
            fields.insert("isSelected".to_owned(), json!(view.hotspot_selection().contains(hotspot.key)));
        }
        state
    });
    json!({
        "assembly": assembly,
        "assemblies": known.views.table.assemblies.as_ref(),
        "count": choices.count.name(),
        "filter": choices.filter,
        "columns": list.columns_state(),
        "rows": rows.collect::<Vec<Value>>(),
        "rowCount": hotspots.row_count(),
        "firstRow": given.start,
        "foundCount": hotspots.found_count(),
        "message": hotspots_message(hotspots, !choices.filter.is_empty() || assembly.is_some()),
    })
}

/// Returns which of `rows` are given: the first ones, or those that end with the one of them that was selected last.
fn given_rows<Rows: ListRows>(rows: &Rows, selection: &ListSelection<Rows>) -> Range<usize> {
    let current = selection.current_selected(rows).and_then(|key| rows.position(key)).map_or(0, |position| position.saturating_add(1));
    let start = current.saturating_sub(MOST_ROWS);
    start..start.saturating_add(MOST_ROWS).min(rows.row_count())
}
