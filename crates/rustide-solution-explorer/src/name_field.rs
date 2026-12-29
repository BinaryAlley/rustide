//! The [`NameField`] type, and what the Solution Explorer does while the name of a file or folder is edited in its row (FILEOP-070 to FILEOP-073, FILEOP-084 to
//! FILEOP-086).

use std::rc::Rc;

use gpui::{AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, FocusHandle, Focusable as _, SharedString, Subscription, WeakEntity, Window};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, CommandHandler, FileAccess, TextField, TextFieldEvent, TreeNameField, dialog_text_field_style};
use rustide_workspace::{NodeKey, SolutionNode};
use serde_json::{Value, json};

use crate::{
    SolutionExplorer,
    explorer_commands::{CANCEL_RENAME, CONFIRM_RENAME, SET_RENAME_TEXT},
    file_nesting_list::file_nesting_handler,
    search_box::run_later,
    tree_paths::path_at_or_above,
};

/// What the commands of the field say while there is none.
const NO_FIELD: &str = "No name is being edited.";

/// What an agent is told that would begin to edit another name while a person edits one (FILEOP-086).
const PERSON_EDITS: &str = "Another name is being edited by the user.";

/// The name of the step that undoes a text put into the field by a command.
const SET_TEXT_STEP: &str = "Set New Name";

/// The field with the name of the file or folder that is being renamed (FILEOP-070).
#[derive(Debug)]
pub(crate) struct NameField {
    /// The key of the node whose name it is.
    key: NodeKey,
    /// The field.
    field: Entity<TextField>,
    /// Why the name in it cannot be used, until the text changes (FILEOP-073).
    message: Option<String>,
    /// Whether a person opened the field or has worked in it. Otherwise it is an agent's, which nobody can leave.
    is_of_person: bool,
    /// Whether it gets the focus when the explorer is drawn next.
    wants_focus: bool,
    /// The text that an agent put into the field, as long as it is there (FILEOP-086).
    agent_text: Option<String>,
    /// The window where the field was drawn, with the subscriptions to its focus there.
    focus_watch: Option<(AnyWindowHandle, [Subscription; 2])>,
    /// The subscription to the field.
    _events: Subscription,
}

impl SolutionExplorer {
    /// Selects the node `key`, whose item has the name `name`, and puts the field in the place of its name, with the text up to `stem` selected (FILEOP-070,
    /// FILEOP-071). Only a person's field gets the focus.
    ///
    /// # Errors
    ///
    /// Returns why the name cannot be edited now: the node is gone, or a person edits another one and an agent asks.
    pub(crate) fn edit_name(&mut self, key: &NodeKey, name: &str, stem: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let is_of_person = !is_agent(context);
        if let Some(open) = &mut self.name_field {
            if open.key == *key {
                open.is_of_person |= is_of_person;
                open.wants_focus |= is_of_person;
                context.notify();
                return Ok(());
            }
            if open.is_of_person && !is_of_person {
                return Err(PERSON_EDITS.to_owned());
            }
        }
        self.close_name_field(context);
        self.select_node(key.as_str(), context)?;
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| {
            let mut field = TextField::new(name, style, field_context).keeping_focus().for_user_only();
            field.select_range(0..stem, field_context);
            field
        });
        let events = context.subscribe(&field, |this, _, event: &TextFieldEvent, field_context| match event {
            TextFieldEvent::Changed => this.follow_typed_name(field_context),
            TextFieldEvent::Submitted(_) => run_later(CONFIRM_RENAME, field_context),
            TextFieldEvent::Cancelled => run_later(CANCEL_RENAME, field_context),
        });
        self.name_field = Some(NameField {
            key: key.clone(),
            field,
            message: None,
            is_of_person,
            wants_focus: is_of_person,
            agent_text: None,
            focus_watch: None,
            _events: events,
        });
        self.follow_name_field(context);
        context.notify();
        Ok(())
    }

    /// Returns whether a name is being edited.
    pub(crate) const fn is_editing_name(&self) -> bool {
        self.name_field.is_some()
    }

    /// Puts `text` into the field (FILEOP-210).
    pub(crate) fn set_rename_text(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_name_access(context)?;
        let is_of_agent = is_agent(context);
        let open = self.name_field.as_mut().ok_or_else(no_field)?;
        if open.field.read(context).text() == text {
            return Ok(());
        }
        open.message = None;
        open.field.update(context, |field, field_context| field.replace_text(text, SET_TEXT_STEP, field_context));
        open.agent_text = is_of_agent.then(|| open.field.read(context).text().to_owned());
        self.follow_name_field(context);
        Ok(())
    }

    /// Renames the item to what the field says and closes the field. A name that cannot be used keeps it open, with the reason (FILEOP-072, FILEOP-073).
    /// Returns the number of the operation that this started, or `None` when the item has that name already.
    pub(crate) fn confirm_rename(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_name_access(context)?;
        let open = self.name_field.as_ref().ok_or_else(no_field)?;
        let (key, text) = (open.key.clone(), open.field.read(context).text().to_owned());
        match self.begin_renaming(Some(key.as_str()), Some(&text), context) {
            Ok(started) => {
                self.close_name_field(context);
                Ok(started)
            }
            Err(reason) => {
                if let Some(refused) = &mut self.name_field {
                    refused.message = Some(reason.clone());
                }
                self.follow_name_field(context);
                Err(self.refused_renaming(Some(key.as_str()), reason, context))
            }
        }
    }

    /// Closes the field, and the old name stays.
    pub(crate) fn cancel_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.name_field.is_none() {
            return Err(no_field());
        }
        self.close_name_field(context);
        Ok(())
    }

    /// Shows the field in the row that its item has now, or closes it when the item has none any more (FILEOP-084).
    pub(crate) fn follow_name_field(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = &self.name_field else { return };
        let row = self.shown_tree().and_then(|tree| tree.rows().row_of(tree.find(&open.key)?));
        let Some(row) = row else {
            self.close_name_field(context);
            return;
        };
        let (explorer, field_id) = (context.weak_entity(), open.field.entity_id());
        let on_press_outside = Rc::new(move |app: &mut App| leave_later(explorer.clone(), field_id, app));
        let shown = TreeNameField { row, field: open.field.clone(), message: open.message.clone().map(SharedString::from), on_press_outside };
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_name_field(Some(shown), tree_context));
    }

    /// Gives the field the focus if it is to have it, and hands the focus of a field that was closed to the tree (FILEOP-085). It leaves the focus where it is
    /// when somebody else has it by now.
    pub(crate) fn follow_name_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(closed) = self.closed_name_field.take()
            && closed.is_focused(window)
        {
            window.focus(&self.focus_handle, context);
        }
        let Some(open) = &mut self.name_field else { return };
        let focus_handle = open.field.focus_handle(context);
        if open.focus_watch.as_ref().is_none_or(|(watched, _)| *watched != window.window_handle()) {
            open.focus_watch = Some((window.window_handle(), watch_focus(&focus_handle, open.field.entity_id(), window, context)));
        }
        if open.wants_focus {
            open.wants_focus = false;
            window.focus(&focus_handle, context);
        }
    }

    /// Returns the name that is being edited with its node and why it cannot be used, or `null` (FILEOP-214). Whoever may not use the item reads only that
    /// there is one (FILEOP-217).
    pub(crate) fn edited_name_state(&self, app: &App) -> Value {
        let Some(open) = &self.name_field else { return Value::Null };
        if self.check_name_access(app).is_err() {
            return json!({ "node": null, "text": null, "message": null });
        }
        json!({ "node": open.key.as_str(), "text": open.field.read(app).text(), "message": open.message })
    }

    /// Checks whether whoever this is done for may use the item whose name is edited (FILEOP-212).
    fn check_name_access(&self, app: &App) -> Result<(), String> {
        let open = self.name_field.as_ref().ok_or_else(no_field)?;
        let (tree, node_id) = self.node_to_rename(Some(open.key.as_str()))?;
        path_at_or_above(tree, node_id).map_or(Ok(()), |path| FileAccess::now(app).check(&path, None))
    }

    /// Takes the message away when the text of the field changed, and brings the row back into view.
    fn follow_typed_name(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = &mut self.name_field else { return };
        open.message = None;
        if open.agent_text.as_deref() != Some(open.field.read(context).text()) {
            open.agent_text = None;
        }
        self.follow_name_field(context);
        let row = self.name_field.as_ref().and_then(|shown| {
            let tree = self.shown_tree()?;
            tree.rows().row_of(tree.find(&shown.key)?)
        });
        if let Some(row) = row {
            self.tree_view.read(context).scroll_to_row(row);
        }
    }

    /// Takes the field away, if there is one.
    fn close_name_field(&mut self, context: &mut Context<'_, Self>) {
        let Some(closed) = self.name_field.take() else { return };
        self.closed_name_field = Some(closed.field.focus_handle(context));
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_name_field(None, tree_context));
        context.notify();
    }
}

/// Returns the handler of the command `id` of the field for a name, acting on `explorer`, or that of another command.
pub(crate) fn name_field_handler(id: CommandId, explorer: Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let handler: CommandHandler = match id {
        SET_RENAME_TEXT => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.set_rename_text(arguments.get("text").unwrap_or_default(), context)))
        }
        CANCEL_RENAME => Rc::new(move |_, app| explorer.update(app, SolutionExplorer::cancel_rename)),
        _ => return file_nesting_handler(id, explorer),
    };
    Some(handler)
}

/// Returns the key of `node` and how long the part of its name is that is selected at first: all of it for a folder, when it `is_folder`, and the part before
/// the extension for a file (FILEOP-071).
pub(crate) fn key_and_stem(node: &SolutionNode, is_folder: bool) -> (NodeKey, usize) {
    let name = node.text();
    (node.key().clone(), if is_folder { name.len() } else { stem_length(name) })
}

/// Returns how long the file name `name` is without its extension. A name that begins with its only dot has none.
pub(crate) fn stem_length(name: &str) -> usize {
    name.rfind('.').filter(|dot| *dot > 0).unwrap_or(name.len())
}

/// Returns why a command of the field failed while there is none.
fn no_field() -> String {
    NO_FIELD.to_owned()
}

/// Returns whether what happens now is done for an agent.
fn is_agent(app: &App) -> bool {
    matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_))
}

/// Has the explorer notice when a person begins to work in the field `field_id` with `focus_handle` in `window`, and when they leave it.
fn watch_focus(focus_handle: &FocusHandle, field_id: EntityId, window: &mut Window, context: &mut Context<'_, SolutionExplorer>) -> [Subscription; 2] {
    let left = focus_handle.clone();
    [
        context.on_focus(focus_handle, window, |this, _, _| {
            if let Some(open) = &mut this.name_field {
                open.is_of_person = true;
            }
        }),
        context.on_blur(focus_handle, window, move |_, blur_window, blur_context| {
            // A field that was not drawn for a moment still has the focus.
            if !(left.is_focused(blur_window) && blur_window.is_window_active()) {
                let explorer = blur_context.weak_entity();
                leave_later(explorer, field_id, blur_context);
            }
        }),
    ]
}

/// Does what leaving the field `field_id` of `explorer` means, after the current update, because the commands update the explorer themselves.
fn leave_later(explorer: WeakEntity<SolutionExplorer>, field_id: EntityId, app: &mut App) {
    app.defer(move |later_app| {
        if let Some(explorer) = explorer.upgrade() {
            leave(&explorer, field_id, later_app);
        }
    });
}

/// Renames the item when the field `field_id` of `explorer` is still open and has a good name, and otherwise keeps the old name. The status bar then has the
/// reason (FILEOP-072). A text that an agent put there renames nothing this way, and a field that no person has worked in stays (FILEOP-086).
fn leave(explorer: &Entity<SolutionExplorer>, field_id: EntityId, app: &mut App) {
    let open = explorer.read(app).name_field.as_ref().filter(|open| open.field.entity_id() == field_id && open.is_of_person);
    let Some(is_of_agent) = open.map(|field| field.agent_text.is_some()) else { return };
    if !is_of_agent {
        let outcome = CommandDispatcher::run(CONFIRM_RENAME, &CommandArguments::default(), app);
        if matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }) {
            return;
        }
    }
    let outcome = CommandDispatcher::run(CANCEL_RENAME, &CommandArguments::default(), app);
    tracing::debug!(?outcome, "the field for a name was left");
}

#[cfg(test)]
#[path = "../tests/unit/name_field.rs"]
mod tests;
