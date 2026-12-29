//! What the tests for agents and the file that is renamed with its type do with an [`ActionShell`] (specs/editor/rename.md: RENAME-037).

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, RenameChanges, RenameTypeFile, Utf16Place};
use rustide_text::TextVersion;
use rustide_user_interface::fixtures::switch_agent_permissions_on;
use serde_json::{Value, json};

use crate::{
    edit_shell::wait_for_the_end_of_the_language_host,
    mcp_shell::text,
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, Standing},
    rename_shell::{APPLY, BOX, CLOSED_FILES, MOVE_FILES, RENAME, RenameBox as _, Renames as _, SET_NAME, class_of, start_renaming},
    workbench::{open_solution_as_a_person, wait_until_loaded},
};

/// The command that changes the check boxes of the open rename.
pub(crate) const SET_OPTIONS: &str = "edit.set-rename-options";

/// The name of the file whose class is renamed.
pub(crate) const CART_NAME: &str = "Cart.cs";

/// The name that the file gets with its class.
pub(crate) const HAMPER_NAME: &str = "Hamper.cs";

/// Both permissions that a rename of a type can need.
pub(crate) const BOTH: [&str; 2] = [CLOSED_FILES, MOVE_FILES];

/// What a rename must leave as it was when it is refused: the texts, the files, the steps to take back and the names in the box.
pub(crate) type Untouched = (Standing, Value, [Value; 3]);

/// Renames a class with its file, as a person or as the agent. The language service answers at once.
pub(crate) trait RenamesTypeFiles {
    /// Answers the newest call for the places: the class of the open document at `file`, which has the name of its file, and one place in each of `others`.
    fn find_type_in(&self, file: &Path, others: &[ChangedFile]);

    /// Returns the change of the open document at `file` to `new_name`, for the text that the newest call for the edits was made for.
    fn type_change(&self, file: &Path, new_name: &str) -> ChangedFile;

    /// Answers the newest call for the edits with the change of the class in `file` and with `others`, and lets nothing happen yet.
    fn answer_type_only(&self, file: &Path, new_name: &str, others: &[ChangedFile]);

    /// Runs `edit.rename` for the class in `file` with `more` arguments, and answers what the language service is asked for. Returns how it ended: for the
    /// agent what its command came to, and for a person what the status bar says.
    fn rename_type_in(&self, is_by_the_agent: bool, file: &Path, new_name: &str, more: &[(&str, &str)], others: &[ChangedFile]) -> Value;

    /// Does what [`Self::rename_type_in`] does with the class of `Cart.cs`, which becomes `Hamper`.
    fn rename_cart(&self, is_by_the_agent: bool, more: &[(&str, &str)], others: &[ChangedFile]) -> Value;

    /// Opens the box at the class in `file`, types `new_name` and lets the language service answer.
    ///
    /// # Errors
    ///
    /// Returns that the box is not open with this name.
    fn open_type_box(&self, is_by_the_agent: bool, file: &Path, new_name: &str, others: &[ChangedFile]) -> Result<(), String>;

    /// Types `new_name` into the box of the class in `file`, and lets the language service answer when it is asked.
    fn type_name(&self, is_by_the_agent: bool, file: &Path, new_name: &str, others: &[ChangedFile]) -> Value;

    /// Presses Enter in the box, and returns how that ended, as [`Self::rename_type_in`] does.
    fn enter(&self, is_by_the_agent: bool) -> Value;

    /// Returns what must be the same after a refusal.
    fn untouched(&self) -> Untouched;

    /// Returns whether the class, its file and, when `has_shelf` says so, the file beside it have the change, and the document goes along unsaved.
    fn is_all_renamed(&self, has_shelf: bool) -> bool;

    /// Returns whether everything is as it was before the rename, but for whether the document has unsaved changes.
    fn is_all_back(&self) -> bool;

    /// Gives agents the permissions `names`.
    fn allow(&self, names: &[&str]);

    /// Returns the part `renameFile` of the open rename, as the agent reads it or as a person does.
    fn file_box(&self, is_by_the_agent: bool) -> Value;

    /// Waits until the status bar tells a person `part`, and returns whether it does.
    fn is_told(&self, part: &str) -> bool;
}

impl RenamesTypeFiles for ActionShell {
    fn find_type_in(&self, file: &Path, others: &[ChangedFile]) {
        self.find_symbol_in(file, Some(RenameTypeFile::Same), others);
    }

    fn type_change(&self, file: &Path, new_name: &str) -> ChangedFile {
        let version = self.service.rename_calls().last().map_or(TextVersion::new(0), |(snapshot, ..)| snapshot.version());
        let end = u32::try_from(6 + class_of(file).len()).unwrap_or_default();
        let edit = ChangedPlace { range: Utf16Place::new(6)..Utf16Place::new(end), text: new_name.to_owned() };
        ChangedFile { path: file.to_path_buf(), text: ChangedText::Open(version), edits: vec![edit] }
    }

    fn answer_type_only(&self, file: &Path, new_name: &str, others: &[ChangedFile]) {
        let files = [self.type_change(file, new_name)].into_iter().chain(others.iter().cloned()).collect();
        self.answer_only(RenameChanges::Renamed { files, conflicts: Vec::new(), has_more_conflicts: false });
    }

    fn rename_type_in(&self, is_by_the_agent: bool, file: &Path, new_name: &str, more: &[(&str, &str)], others: &[ChangedFile]) -> Value {
        let (places_count, edits_count) = (self.service.rename_places_calls().len(), self.service.rename_calls().len());
        let path = file.to_string_lossy().into_owned();
        let arguments: Vec<(&str, &str)> = [("path", path.as_str()), ("newName", new_name)].into_iter().chain(more.iter().copied()).collect();
        let outcome = if is_by_the_agent {
            self.run_for_the_agent(RENAME, &arguments)
        } else {
            let own = self.shell.run(RENAME, &arguments);
            if let CommandOutcome::Failed { message } = own {
                return json!({ "status": "failed", "message": message });
            }
            None
        };
        self.shell.settle();
        if self.service.rename_places_calls().len() > places_count {
            self.find_type_in(file, others);
        }
        if self.service.rename_calls().len() > edits_count {
            self.answer_type_only(file, new_name, others);
        }
        self.let_end();
        if is_by_the_agent { self.ending(outcome.as_ref()) } else { told_to_a_person(self) }
    }

    fn rename_cart(&self, is_by_the_agent: bool, more: &[(&str, &str)], others: &[ChangedFile]) -> Value {
        self.rename_type_in(is_by_the_agent, &self.cart(), "Hamper", more, others)
    }

    fn open_type_box(&self, is_by_the_agent: bool, file: &Path, new_name: &str, others: &[ChangedFile]) -> Result<(), String> {
        let opened = self.run_for(is_by_the_agent, RENAME, &[("path", &file.to_string_lossy())]);
        self.find_type_in(file, others);
        let typed = self.type_name(is_by_the_agent, file, new_name, others);
        let state = self.open_rename();
        if text(&state, "newName") == new_name {
            Ok(())
        } else {
            Err(format!("no box with the name: {opened:?}, {typed}, {state}, {}", self.shell.state("shell.status-bar")))
        }
    }

    fn type_name(&self, is_by_the_agent: bool, file: &Path, new_name: &str, others: &[ChangedFile]) -> Value {
        let edits = self.service.rename_calls().len();
        let outcome = self.run_for(is_by_the_agent, SET_NAME, &[("name", new_name)]);
        if self.service.rename_calls().len() > edits {
            self.answer_type_only(file, new_name, others);
        }
        // The disk is asked about the new name on another thread.
        self.shell.wait_until(|_| self.open_rename().is_null() || !self.file_box(false).get("isEnabled").is_none_or(Value::is_null));
        self.shell.settle();
        self.ending(outcome.as_ref())
    }

    fn enter(&self, is_by_the_agent: bool) -> Value {
        let outcome = self.run_for(is_by_the_agent, APPLY, &[]);
        self.let_end();
        if is_by_the_agent { self.ending(outcome.as_ref()) } else { told_to_a_person(self) }
    }

    fn untouched(&self) -> Untouched {
        (self.now(), self.shell.state("shell.undo-steps"), self.names_in_box())
    }

    fn is_all_renamed(&self, has_shelf: bool) -> bool {
        let now = self.now();
        let expected = if has_shelf { format!("{ADDED}{SHELF}") } else { SHELF.to_owned() };
        now.document(HAMPER_NAME) == Some((CART.replace("Cart", "Hamper").as_str(), true))
            && now.document(CART_NAME).is_none()
            && named(&now, CART_NAME).is_none()
            && named(&now, HAMPER_NAME) == Some(CART)
            && fs::read_to_string(self.shelf()).is_ok_and(|on_disk| on_disk == expected)
    }

    fn is_all_back(&self) -> bool {
        let now = self.now();
        now.document(CART_NAME).is_some_and(|(shown, _)| shown == CART)
            && now.document(HAMPER_NAME).is_none()
            && named(&now, HAMPER_NAME).is_none()
            && named(&now, CART_NAME) == Some(CART)
            && fs::read_to_string(self.shelf()).is_ok_and(|on_disk| on_disk == SHELF)
    }

    fn allow(&self, names: &[&str]) {
        self.shell.context.update(|app| switch_agent_permissions_on(app, names));
    }

    fn file_box(&self, is_by_the_agent: bool) -> Value {
        let state = if is_by_the_agent { self.read(BOX) } else { self.open_rename() };
        state.get("renameFile").cloned().unwrap_or_default()
    }

    fn is_told(&self, part: &str) -> bool {
        self.shell.wait_until(|own| text(&own.state("shell.status-bar"), "text").contains(part))
    }
}

/// Starts the app as [`start_renaming`] does, with a solution of one project whose file has `items` in it and was never evaluated, and returns the project's
/// path too.
///
/// # Errors
///
/// Returns why the app could not be started.
pub(crate) fn start_with_a_project(permissions: &[&str], items: &str) -> Result<(ActionShell, PathBuf), Box<dyn Error>> {
    let shell = start_renaming(permissions)?;
    let project = shell.solution_folder().join("Shop.csproj");
    fs::write(&project, project_with(items))?;
    let solution = shell.solution_folder().join("Shop.slnx");
    fs::write(&solution, "<Solution><Project Path=\"Shop.csproj\" /></Solution>")?;
    let outcome = open_solution_as_a_person(&shell.shell.context, &solution);
    if outcome != CommandOutcome::Completed {
        return Err(format!("the solution did not open: {outcome:?}").into());
    }
    wait_until_loaded(&shell.shell.context, &shell.shell.workbench);
    // What the status bar says of the host would come over what it says of the rename.
    wait_for_the_end_of_the_language_host(&shell.shell.context, &shell.solution_folder())?;
    shell.shell.settle();
    shell.open_as_a_person(&shell.cart())?;
    Ok((shell, project))
}

/// Returns the text of a project file with `items`.
pub(crate) fn project_with(items: &str) -> String {
    format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup><ItemGroup>{items}</ItemGroup></Project>"
    )
}

/// Returns the text of the file on disk in `standing` whose name is `name` in the same letter case, or `None` without one.
pub(crate) fn named<'standing>(standing: &'standing Standing, name: &str) -> Option<&'standing str> {
    standing.on_disk.iter().find(|(path, _)| path.file_name().is_some_and(|own| own == name)).map(|(_, own)| own.as_str())
}

/// Returns what the status bar tells a person, in the form of how a command ended.
fn told_to_a_person(shell: &ActionShell) -> Value {
    json!({ "status": null, "message": text(&shell.shell.state("shell.status-bar"), "text") })
}
