//! What the pointer does with breakpoints in the margin (BREAKPOINT-001, BREAKPOINT-015, BREAKPOINT-020, BREAKPOINT-068, BREAKPOINT-100), and the same rows in
//! the context menu of the editor (BREAKPOINT-106).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AnyView, App, AppContext as _, Entity};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_editor_view::{EDITOR_BREAKPOINT_ROWS, StructureProviders, TextInUse};
use rustide_user_interface::{
    BreakpointId, CommandDispatcher, DocumentWell, FileAccess, IndicatorMargin, ListedBreakpoint, RegistrationError, register_indicator_margin,
    register_menu_group_rows,
};

use crate::{
    breakpoint_bar::BreakpointBar,
    breakpoint_commands::{ACTIONS, ADD_TO_GROUP, CONDITIONS, EXPORT, LABELS, NEW_GROUP, REMOVE, SET, SWITCH, TOGGLE},
    breakpoint_target::{FILE, LINE, breakpoints_on},
    breakpoints_view::BreakpointsView,
    inserting_breakpoints::inserting_menu,
    window_menus::{GROUP_MENU, group_menu},
};

/// Returns the arguments that name `line` of the file at `path`.
pub(crate) fn arguments_for(path: &Path, line: u32) -> CommandArguments {
    CommandArguments::default().with(FILE, path.to_string_lossy()).with(LINE, line.to_string())
}

/// Returns what the command that switches the breakpoints `there` of a line does now.
pub(crate) fn switch_word(there: &[&ListedBreakpoint]) -> &'static str {
    if there.iter().any(|listed| listed.breakpoint.is_enabled) { "Disable" } else { "Enable" }
}

/// Returns the rows of the menu of the margin beside `line` of the file at `path`: that of the dot, or that which sets a breakpoint when none begins there.
fn menu_rows(view: &BreakpointsView, path: &Path, line: u32, app: &App) -> Vec<MenuItem> {
    let there = breakpoints_on(view.service().read(app), path, line);
    let row = |id: CommandId| MenuCommandRow::new(id).with_argument(FILE, &path.to_string_lossy()).with_argument(LINE, &line.to_string());
    if there.is_empty() {
        return inserting_menu(row);
    }
    let switch = row(SWITCH).with_own_label(format!("{} Breakpoint", switch_word(&there)));
    let command = |id| MenuItem::CommandRow(row(id));
    let ids: Vec<BreakpointId> = there.iter().map(|listed| listed.id).collect();
    vec![
        command(REMOVE),
        MenuItem::CommandRow(switch),
        MenuItem::Separator,
        command(CONDITIONS),
        command(ACTIONS),
        command(LABELS),
        MenuItem::Separator,
        MenuItem::Submenu { label: GROUP_MENU, items: group_menu(view, &ids, row, (NEW_GROUP, ADD_TO_GROUP), app) },
        MenuItem::Separator,
        command(EXPORT),
    ]
}

/// Returns the file and the line of the caret in the text that has the keyboard, counted from one, when that is the document of a file in which breakpoints can
/// be and which whoever asks right now may use (BREAKPOINT-106).
fn line_in_use(app: &App) -> Option<(PathBuf, u32)> {
    let text = TextInUse::find(app).filter(|text| text.is_document(app))?;
    let path = text.file(app);
    let can_have_breakpoints = path.is_absolute() && StructureProviders::now(app).of(&path).is_some_and(|provider| provider.knows_pause_places());
    if !can_have_breakpoints || FileAccess::now(app).check(&path, None).is_err() {
        return None;
    }
    let line = u32::try_from(text.caret_line(app)?.get().saturating_add(1)).ok()?;
    Some((path, line))
}

/// Makes the submenu Breakpoint of the editor's context menu that of the breakpoints of `view`: the rows of the margin for the line of the caret, and above
/// those that insert one the plain breakpoint, for which the margin has its click.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when another feature gives these rows.
pub(crate) fn register_editor_rows(app: &mut App, view: &Entity<BreakpointsView>) -> Result<(), RegistrationError> {
    let view = view.clone();
    let rows = move |menu_app: &App| {
        let Some((path, line)) = line_in_use(menu_app) else { return Vec::new() };
        let listed = view.read(menu_app);
        let mut rows = menu_rows(listed, &path, line, menu_app);
        if breakpoints_on(listed.service().read(menu_app), &path, line).is_empty() {
            let set = MenuCommandRow::new(SET).with_argument(FILE, &path.to_string_lossy()).with_argument(LINE, &line.to_string());
            rows.insert(0, MenuItem::CommandRow(set.with_label("Insert Breakpoint").with_icon("breakpoint")));
        }
        rows
    };
    register_menu_group_rows(app, EDITOR_BREAKPOINT_ROWS, Rc::new(rows))
}

/// Makes the margin of the editors that of the breakpoints of `view`.
///
/// # Errors
///
/// Returns [`RegistrationError::IndicatorMarginTaken`] when another feature has it.
pub(crate) fn register_breakpoint_margin(app: &mut App, view: &Entity<BreakpointsView>, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    let service = view.read(app).service().clone();
    let (listed, looked_at, shown, well) = (view.clone(), service.clone(), service, documents.clone());
    let margin = IndicatorMargin {
        pointed_icon: "breakpoint-pointed",
        press: Rc::new(|path, line, press_app| {
            let outcome = CommandDispatcher::run(TOGGLE, &arguments_for(path, line), press_app);
            tracing::debug!(?outcome, "the margin was pressed");
        }),
        menu: Rc::new(move |path, line, menu_app| menu_rows(listed.read(menu_app), path, line, menu_app)),
        lines_with_box: Rc::new(move |path, asked_app| looked_at.read(asked_app).in_file(path).map(|there| there.breakpoint.line()).collect()),
        open_box: Rc::new(move |path, line, box_app| {
            let bar = box_app.new(|context| BreakpointBar::new(&shown, path, line, context));
            BreakpointBar::find_member(&bar, &well, box_app);
            AnyView::from(bar)
        }),
    };
    register_indicator_margin(app, margin)
}
