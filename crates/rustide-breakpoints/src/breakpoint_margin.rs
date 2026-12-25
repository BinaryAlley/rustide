//! What the pointer does with breakpoints in the margin (BREAKPOINT-001, BREAKPOINT-015, BREAKPOINT-020).

use std::{path::Path, rc::Rc};

use gpui::{AnyView, App, AppContext as _, Entity};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{
    BreakpointService, CommandDispatcher, DocumentWell, IndicatorMargin, ListedBreakpoint, RegistrationError, register_indicator_margin,
};

use crate::{
    breakpoint_bar::BreakpointBar,
    breakpoint_commands::{ACTIONS, CONDITIONS, EXPORT, LABELS, NEW_GROUP, REMOVE, SWITCH, TOGGLE},
    breakpoint_target::{FILE, LINE, breakpoints_on},
};

/// Returns the arguments that name `line` of the file at `path`.
pub(crate) fn arguments_for(path: &Path, line: u32) -> CommandArguments {
    CommandArguments::default().with(FILE, path.to_string_lossy()).with(LINE, line.to_string())
}

/// Returns what the command that switches the breakpoints `there` of a line does now.
pub(crate) fn switch_word(there: &[&ListedBreakpoint]) -> &'static str {
    if there.iter().any(|listed| listed.breakpoint.is_enabled) { "Disable" } else { "Enable" }
}

/// Returns the rows of the menu of the dot beside `line` of the file at `path`, or none when no breakpoint begins there.
fn menu_rows(service: &BreakpointService, path: &Path, line: u32) -> Vec<MenuItem> {
    let there = breakpoints_on(service, path, line);
    if there.is_empty() {
        return Vec::new();
    }
    let row = |id: CommandId| MenuCommandRow::new(id).with_argument(FILE, &path.to_string_lossy()).with_argument(LINE, &line.to_string());
    let switch = row(SWITCH).with_own_label(format!("{} Breakpoint", switch_word(&there)));
    let command = |id| MenuItem::CommandRow(row(id));
    vec![
        command(REMOVE),
        MenuItem::CommandRow(switch),
        MenuItem::Separator,
        command(CONDITIONS),
        command(ACTIONS),
        command(LABELS),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Add to Breakpoint Group", items: vec![command(NEW_GROUP)] },
        MenuItem::Separator,
        command(EXPORT),
    ]
}

/// Makes the margin of the editors that of the breakpoints of `service`.
///
/// # Errors
///
/// Returns [`RegistrationError::IndicatorMarginTaken`] when another feature has it.
pub(crate) fn register_breakpoint_margin(
    app: &mut App,
    service: &Entity<BreakpointService>,
    documents: &Entity<DocumentWell>,
) -> Result<(), RegistrationError> {
    let (listed, looked_at, shown, well) = (service.clone(), service.clone(), service.clone(), documents.clone());
    let margin = IndicatorMargin {
        pointed_icon: "breakpoint-pointed",
        press: Rc::new(|path, line, press_app| {
            let outcome = CommandDispatcher::run(TOGGLE, &arguments_for(path, line), press_app);
            tracing::debug!(?outcome, "the margin was pressed");
        }),
        menu: Rc::new(move |path, line, menu_app| menu_rows(listed.read(menu_app), path, line)),
        lines_with_box: Rc::new(move |path, asked_app| looked_at.read(asked_app).in_file(path).map(|there| there.breakpoint.line()).collect()),
        open_box: Rc::new(move |path, line, box_app| {
            let bar = box_app.new(|context| BreakpointBar::new(&shown, path, line, context));
            BreakpointBar::find_member(&bar, &well, box_app);
            AnyView::from(bar)
        }),
    };
    register_indicator_margin(app, margin)
}
