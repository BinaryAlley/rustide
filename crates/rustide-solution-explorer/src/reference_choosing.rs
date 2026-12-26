//! What the commands of the dialog for references to projects do, with or without its window (REFS-001 to REFS-014, REFS-051, REFS-052).

use std::path::Path;

use gpui::{App, AppContext as _, Context, WeakEntity};
use rustide_commands::{AgentPermission, CommandArguments};
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, FileAccess, ListRows as _, SelectionChange, SettingsRegistry, StatePart, SystemEncoding};
use serde_json::{Value, json};

use crate::{
    SolutionExplorer,
    project_references::written_plainly,
    reference_column::{COLUMNS_SETTING, columns_state},
    reference_dialog::ReferenceDialog,
    reference_facts::{ReferenceFacts, add_projects},
    reference_form::ReferenceForm,
    reference_rows::{OtherProject, ReferenceRows},
    solution_explorer::no_solution,
};

/// What the commands of the dialog say while it is closed.
const NO_DIALOG: &str = "The dialog for references is not open.";

impl SolutionExplorer {
    /// Opens the dialog for the references of `project` with what is known now. What the disk and the other projects say follows from the background.
    pub(crate) fn open_references(&mut self, project: OtherProject, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.solution.read(context).session().is_none() {
            return Err(no_solution());
        }
        let window = ReferenceDialog::open(&context.entity(), &project.name, context).map_err(|error| error.to_string())?;
        let session = self.solution.read(context).session();
        self.references = session.map(|session| ReferenceForm::new(project, session, window));
        drop(self.reference_selection.clear());
        self.follow_references(context);
        context.notify();
        Ok(())
    }

    /// Keeps the open dialog in step with the solution: it looks things up again after a change, one time after the other, and closes with the project.
    pub(crate) fn follow_references(&mut self, context: &mut Context<'_, Self>) {
        let Some(form) = &mut self.references else { return };
        let target = form.project().path.clone();
        let session = self.solution.read(context).session().filter(|session| {
            let mut projects = Vec::new();
            add_projects(session.solution().entries(), &mut projects);
            projects.iter().any(|project| is_same_path(&project.path, &target))
        });
        let Some(session) = session else {
            self.close_references(context);
            return;
        };
        if !form.wants_look_up(session.version()) {
            return;
        }
        let (session, detection) = (session.clone(), SystemEncoding::detection(context));
        let looking = context.background_spawn(async move { ReferenceFacts::look_up(&session, &target, detection) });
        form.follow_look_up(context.spawn(async move |explorer: WeakEntity<Self>, task_context| {
            let facts = looking.await;
            if explorer.update(task_context, |this, update_context| this.take_facts(facts, update_context)).is_err() {
                tracing::debug!("the Solution Explorer was gone before it knew which projects can be referenced");
            }
        }));
    }

    /// Shows in the dialog what was found out, with the same project selected as before.
    fn take_facts(&mut self, facts: ReferenceFacts, context: &mut Context<'_, Self>) {
        let Some(form) = &mut self.references else { return };
        let selected = self.reference_selection.current_selected(form.rows()).and_then(|key| form.rows().project(key)).map(|project| project.path.clone());
        form.take_facts(facts);
        drop(self.reference_selection.clear());
        if let Some(key) = selected.and_then(|path| form.rows().find(&path)) {
            drop(self.reference_selection.select(form.rows(), key, SelectionChange::Only));
        }
        self.follow_references(context);
        context.notify();
    }

    /// Returns the open dialog, and the key of the row for the project file that `arguments` name, or else of the selected one.
    fn row_for(&mut self, arguments: &CommandArguments, access: &FileAccess) -> Result<(&mut ReferenceForm, usize), String> {
        let form = self.references.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?;
        let key = match arguments.get("project") {
            Some(text) => {
                let path = written_plainly(Path::new(text));
                if path.is_absolute() {
                    access.check(&path, None)?;
                }
                let found = form.rows().find(&path).filter(|key| form.rows().position(*key).is_some());
                found.ok_or_else(|| format!("The dialog does not list {text}."))?
            }
            None => self.reference_selection.current_selected(form.rows()).ok_or_else(|| "No project is selected.".to_owned())?,
        };
        if let Some(project) = form.rows().project(key) {
            access.check(&project.path, None)?;
        }
        Ok((form, key))
    }

    /// Selects the row that `arguments` name (REFS-004).
    pub(crate) fn select_reference(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (form, key) = self.row_for(arguments, &FileAccess::now(context))?;
        let rows = form.rows().clone();
        drop(self.reference_selection.select(&rows, key, SelectionChange::Only));
        context.notify();
        Ok(())
    }

    /// Turns the check over of the row that `arguments` name, or of the selected one (REFS-004). One that cannot be turned over says why (REFS-009, REFS-021).
    pub(crate) fn toggle_reference(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let (form, key) = self.row_for(arguments, &access)?;
        let toggled = form.toggle(key, &access);
        let own = form.project().path.clone();
        context.notify();
        // The reason names the projects of a circle (REFS-009).
        toggled.map_err(|reason| self.refused_naming(Some(own), reason, context))
    }

    /// Leaves only the rows with `text` in their names (REFS-005).
    pub(crate) fn search_references(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.references.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?.search(text, CommandDispatcher::origin(context));
        context.notify();
        Ok(())
    }

    /// Returns why OK in the dialog does nothing now, if that is so.
    pub(crate) fn check_can_confirm_references(&self, app: &App) -> Result<(), String> {
        if self.references.is_none() { Err(NO_DIALOG.to_owned()) } else { self.check_can_operate(app) }
    }

    /// Makes what is checked and unchecked in the dialog, in one operation whose number is returned, or closes it when that is nothing (REFS-006).
    pub(crate) fn confirm_references(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_can_confirm_references(context)?;
        let change = self.references.as_ref().map(ReferenceForm::change).ok_or_else(|| NO_DIALOG.to_owned())?;
        if change.count() == 0 {
            self.close_references(context);
            return Ok(None);
        }
        self.change_references(change, context)
    }

    /// Returns what an agent needs for OK now: Delete Files when a reference was unchecked (REFS-051).
    pub(crate) fn needs_of_confirming(&self) -> Vec<&'static AgentPermission> {
        let removes = self.references.as_ref().is_some_and(|form| !form.change().removed.is_empty());
        if removes { vec![&DELETE_FILES] } else { Vec::new() }
    }

    /// Returns whether Cancel in the dialog has an operation to stop first.
    pub(crate) const fn has_change_to_cancel(&self) -> bool {
        self.references.is_some() && self.operations.is_running()
    }

    /// Closes the dialog without changing anything (REFS-006).
    pub(crate) fn cancel_references(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.references.is_none() {
            return Err(NO_DIALOG.to_owned());
        }
        self.close_references(context);
        Ok(())
    }

    /// Closes the dialog if it is open.
    pub(crate) fn close_references(&mut self, context: &mut Context<'_, Self>) {
        if let Some(form) = self.references.take() {
            form.close(context);
            drop(self.reference_selection.clear());
            context.notify();
        }
    }

    /// Returns the key of the selected row of the dialog, while it is among the rows.
    pub(crate) fn selected_reference_row(&self) -> Option<(&ReferenceRows, usize)> {
        let rows = self.references.as_ref()?.rows();
        self.reference_selection.current_selected(rows).map(|key| (rows, key))
    }

    /// Returns the dialog as state, or null while it is closed (REFS-051).
    pub(crate) fn references_state(&self, part: StatePart, app: &App) -> Value {
        let Some(form) = &self.references else { return Value::Null };
        let mut state = form.to_json(part, self.selected_reference_row().map(|(_, key)| key), (CommandDispatcher::origin(app), &FileAccess::now(app)));
        if let Some(fields) = state.as_object_mut() {
            fields.insert("columns".to_owned(), columns_state(&SettingsRegistry::get(app, &COLUMNS_SETTING)));
            fields.insert("isConfirmEnabled".to_owned(), json!(self.check_can_confirm_references(app).is_ok()));
        }
        state
    }
}
