//! The commands that part the document well into groups and move tabs between them (DOCWELL-078 to DOCWELL-085).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandError, CommandId};

use crate::{
    CommandDispatcher, CommandHandler, DocumentError, DocumentWell, SplitAxis,
    document_commands::{OPTIONAL_DOCUMENT_PARAMETERS, activating, document_path, with_plain_path},
    document_well::MovedTabs,
};

/// Shows a document above the one whose tab is beside its own.
pub(crate) const NEW_HORIZONTAL_DOCUMENT_GROUP: CommandId = CommandId::new("window.new-horizontal-document-group");

/// Shows a document at the left of the one whose tab is beside its own.
pub(crate) const NEW_VERTICAL_DOCUMENT_GROUP: CommandId = CommandId::new("window.new-vertical-document-group");

/// Moves a tab into the group after its own.
pub(crate) const MOVE_TO_NEXT_DOCUMENT_GROUP: CommandId = CommandId::new("window.move-to-next-document-group");

/// Moves all tabs of a group into the group after it.
pub(crate) const MOVE_ALL_TO_NEXT_DOCUMENT_GROUP: CommandId = CommandId::new("window.move-all-to-next-document-group");

/// Moves a tab into the group before its own.
pub(crate) const MOVE_TO_PREVIOUS_DOCUMENT_GROUP: CommandId = CommandId::new("window.move-to-previous-document-group");

/// Moves all tabs of a group into the group before it.
pub(crate) const MOVE_ALL_TO_PREVIOUS_DOCUMENT_GROUP: CommandId = CommandId::new("window.move-all-to-previous-document-group");

/// Registers the commands, whose handlers act on `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_document_group_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let parting = [
        (Command::new(NEW_HORIZONTAL_DOCUMENT_GROUP, "New Horizontal Document Group").with_icon("new-horizontal-document-group"), SplitAxis::Column),
        (Command::new(NEW_VERTICAL_DOCUMENT_GROUP, "New Vertical Document Group").with_icon("new-vertical-document-group"), SplitAxis::Row),
    ];
    for (command, axis) in parting {
        let part = move |well: &mut DocumentWell, path: &Path, context: &mut Context<'_, DocumentWell>| well.part_group(path, axis, context);
        register(app, documents, command, move |well, path| well.can_part_group(path, axis), part)?;
    }
    let moving = [
        (MOVE_TO_NEXT_DOCUMENT_GROUP, "Move to Next Document Group", MovedTabs::One, true),
        (MOVE_ALL_TO_NEXT_DOCUMENT_GROUP, "Move All to Next Document Group", MovedTabs::WholeGroup, true),
        (MOVE_TO_PREVIOUS_DOCUMENT_GROUP, "Move to Previous Document Group", MovedTabs::One, false),
        (MOVE_ALL_TO_PREVIOUS_DOCUMENT_GROUP, "Move All to Previous Document Group", MovedTabs::WholeGroup, false),
    ];
    for (id, title, moved, is_forward) in moving {
        let move_tabs =
            move |well: &mut DocumentWell, path: &Path, context: &mut Context<'_, DocumentWell>| well.move_to_neighbor_group(path, moved, is_forward, context);
        register(app, documents, Command::new(id, title), move |well, path| well.has_neighbor_group(path, is_forward), move_tabs)?;
    }
    Ok(())
}

/// Registers `command`, which does `act` with the document that its argument names, or with the active one. It is enabled while `is_possible` holds for the tab
/// of any document, because the argument can name each of them.
fn register(
    app: &mut App,
    documents: &Entity<DocumentWell>,
    command: Command,
    is_possible: impl Fn(&DocumentWell, &Path) -> bool + 'static,
    act: impl Fn(&mut DocumentWell, &Path, &mut Context<'_, DocumentWell>) -> Result<(), DocumentError> + Copy + 'static,
) -> Result<(), CommandError> {
    let id = command.id;
    let act_documents = documents.clone();
    let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&act_documents, arguments, handler_app)?;
        with_plain_path(&act_documents, &path, handler_app, move |well, plain, plain_app| {
            activating(plain_app, |act_app| well.update(act_app, |opened, context| act(opened, plain, context)).map_err(|error| error.to_string()))
        })
    });
    CommandDispatcher::register(app, command.with_parameters(OPTIONAL_DOCUMENT_PARAMETERS), Some(handler))?;
    let enabled_documents = documents.clone();
    let enablement = Rc::new(move |enabled_app: &App| {
        let well = enabled_documents.read(enabled_app);
        // The tabs of a group are alike in this, so the one that each shows stands for all.
        well.shown_in_groups().iter().any(|shown| is_possible(well, shown.path()))
    });
    CommandDispatcher::set_enablement(app, id, enablement);
    Ok(())
}
