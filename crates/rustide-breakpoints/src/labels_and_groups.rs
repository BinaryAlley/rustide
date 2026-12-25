//! The commands that change the labels and the group of the breakpoints of a line, which the menu of the dot has (BREAKPOINT-020, BREAKPOINT-068,
//! BREAKPOINT-069, BREAKPOINT-074).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, DocumentWell};

use crate::{
    breakpoint_commands::{ADD_TO_GROUP, LABELS, NEW_GROUP},
    breakpoint_target::{BreakpointTarget, FILE_AND_LINE_PARAMETERS, PLACE_PARAMETERS},
    breakpoints_view::BreakpointsView,
    window_commands::{GROUP, argument},
    words_dialog::open_words_dialog,
    words_form::WordsPurpose,
};

/// The inputs of [`ADD_TO_GROUP`].
const GROUP_PARAMETERS: &[CommandParameter] = &[
    FILE_AND_LINE_PARAMETERS[0],
    FILE_AND_LINE_PARAMETERS[1],
    CommandParameter {
        name: GROUP,
        description: "The name of the group that the breakpoints of the line are put into. An empty one takes them out of theirs. It has to be given.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers the commands for the breakpoints of `view`, which without a line act at the caret of the active one of `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_labels_and_groups(app: &mut App, view: &Entity<BreakpointsView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let dialogs = [
        (Command::new(LABELS, "Edit labels...").with_shortcut("Alt+F9, L"), WordsPurpose::Labels),
        (Command::new(NEW_GROUP, "New breakpoint group..."), WordsPurpose::NewGroup),
    ];
    for (command, purpose) in dialogs {
        let (asked, well) = (view.clone(), documents.clone());
        let open: CommandHandler = Rc::new(move |arguments, run_app| {
            let target = BreakpointTarget::of(arguments, &well, run_app)?;
            let ids = target.required_breakpoints(asked.read(run_app).service().read(run_app))?;
            open_words_dialog(&asked, purpose, ids, run_app)
        });
        CommandDispatcher::register(app, command.with_parameters(PLACE_PARAMETERS), Some(open))?;
    }
    let (changed, well) = (view.clone(), documents.clone());
    let add: CommandHandler = Rc::new(move |arguments, run_app| {
        let group = argument(arguments, GROUP)?;
        let target = BreakpointTarget::of(arguments, &well, run_app)?;
        let ids = target.required_breakpoints(changed.read(run_app).service().read(run_app))?;
        changed.update(run_app, |this, context| this.put_into_group(&ids, group, context))
    });
    CommandDispatcher::register(app, Command::new(ADD_TO_GROUP, "Add Breakpoint to Group").with_parameters(GROUP_PARAMETERS), Some(add))
}
