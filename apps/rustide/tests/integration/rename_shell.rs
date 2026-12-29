//! What the tests for the limits of agents that rename a symbol do with an [`ActionShell`] (specs/editor/rename.md: RENAME-023, RENAME-034 and RENAME-035).

use std::{error::Error, fs, io, path::Path};

use rustide_automation::RunOutcome;
use rustide_commands::CommandOutcome;
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, DocumentDiagnostics, QuickAction, QuickActionId, QuickActionKind, RenameChanges, RenameConflict, RenameOverloads,
    RenamePlace, RenamePlaceKind, RenamePlaces, RenameTypeFile, RenamedFile, RenamedSymbol, Utf16Place,
};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{
    AgentConnections,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, McpShell, text},
    quick_action_shell::{ADDED, ActionShell, CART, OPERATIONS, SHELF, Standing, operation_in},
};

/// The command that renames.
pub(crate) const RENAME: &str = "edit.rename";

/// The permission to write files that are not open.
pub(crate) const CLOSED_FILES: &str = "Change Closed Files";

/// The permission to rename files.
pub(crate) const MOVE_FILES: &str = "Rename and Move Files";

/// The name of the file beside `Cart.cs`, which is not open.
pub(crate) const SHELF_NAME: &str = "Shelf5524.cs";

/// How a person takes away what an agent was allowed, at once and without letting anything else happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Loss {
    /// MCP is switched off.
    Mcp,
    /// The permission [`CLOSED_FILES`] is switched off.
    Permission,
    /// The permission [`MOVE_FILES`] is switched off.
    MovePermission,
    /// The connection of the agent ends.
    Connection,
}

/// What is at the path of a file when the answer of the language service comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Present {
    /// The text that the answer is for.
    TheText,
    /// Another text.
    AnotherText,
    /// Nothing.
    Nothing,
}

/// Every [`Present`].
pub(crate) const EVERY_PRESENT: [Present; 3] = [Present::TheText, Present::AnotherText, Present::Nothing];

/// Starts the app in which `Cart.cs` is open with the caret in the name of its class, the language can rename, and agents have `permissions`.
///
/// # Errors
///
/// Returns why the app could not be started.
pub(crate) fn start_renaming(permissions: &[&str]) -> Result<ActionShell, Box<dyn Error>> {
    let action = QuickAction {
        id: QuickActionId::new(1),
        title: "Tidy up".to_owned(),
        group: 0,
        kind: QuickActionKind::Refactoring,
        diagnostic: None,
        children: Vec::new(),
    };
    let shell = ActionShell::with(permissions, vec![action], DocumentDiagnostics::default())?;
    shell.service.offer_rename();
    Ok(shell)
}

/// Puts `present` at `path`, where the file with the expected text is.
///
/// # Errors
///
/// Returns why the file could not be replaced.
pub(crate) fn place(present: Present, path: &Path) -> io::Result<()> {
    match present {
        Present::TheText => Ok(()),
        Present::AnotherText => fs::write(path, "class Other { }\n"),
        Present::Nothing => fs::remove_file(path),
    }
}

/// Returns the answer that changes `files` without a conflict.
pub(crate) const fn changing(files: Vec<ChangedFile>) -> RenameChanges {
    RenameChanges::Renamed { files, conflicts: Vec::new(), has_more_conflicts: false }
}

/// Returns a conflict at the start of the file at `path`.
pub(crate) fn conflict_in(path: &Path) -> RenameConflict {
    RenameConflict { path: path.to_path_buf(), range: Utf16Place::new(0)..Utf16Place::new(1) }
}

/// Renames the class of `Cart.cs` to `Hamper`, as a person or as an agent.
pub(crate) trait Renames {
    /// Starts the rename as the agent of the shell.
    fn rename(&self) -> Option<RunOutcome>;

    /// Starts the rename as `agent`.
    fn rename_as(&self, agent: &Agent) -> Option<RunOutcome>;

    /// Starts the rename as a person.
    fn rename_as_a_person(&self) -> CommandOutcome;

    /// Finds the class for the newest call for the places, so that the edits are asked for.
    fn find_places(&self);

    /// Answers the newest call for the edits with `changes`, and lets nothing happen yet.
    fn answer_only(&self, changes: RenameChanges);

    /// Answers the newest call for the edits with `changes`, and lets everything happen that comes of it.
    fn answer_rename(&self, changes: RenameChanges);

    /// Lets everything happen that has begun, such as the writing of files on other threads.
    fn let_end(&self);

    /// Returns the change of `Cart.cs`, for the text that the newest call for the edits was made for.
    fn cart_rename(&self) -> ChangedFile;

    /// Renames in `Cart.cs` and in the file beside it, which is not open, as a person or as the agent, and returns whether both have the change.
    fn rename_both(&self, is_by_the_agent: bool) -> bool;

    /// Returns whether `Cart.cs` has the change in its document, and the file beside it on disk.
    fn is_renamed(&self) -> (bool, bool);

    /// Takes away what the agent was allowed, and lets nothing else happen.
    fn lose(&self, loss: Loss);

    /// Returns how what `outcome` started has ended, as a person reads it, which also works when no agent is answered any more.
    fn ending_of(&self, outcome: Option<&RunOutcome>) -> Value;

    /// Returns what there is to change at this moment.
    fn now(&self) -> Standing;

    /// Runs `id` as the agent, and lets everything happen that comes of it.
    fn run_for_the_agent(&self, id: &str, arguments: &[(&str, &str)]) -> Option<RunOutcome>;
}

impl Renames for ActionShell {
    fn rename(&self) -> Option<RunOutcome> {
        self.rename_as(&self.agent)
    }

    fn rename_as(&self, agent: &Agent) -> Option<RunOutcome> {
        let outcome = self.shell.run_as(agent, RENAME, &[("path", &self.cart().to_string_lossy()), ("newName", "Hamper")]);
        self.shell.settle();
        outcome
    }

    fn rename_as_a_person(&self) -> CommandOutcome {
        let outcome = self.shell.run(RENAME, &[("path", &self.cart().to_string_lossy()), ("newName", "Hamper")]);
        self.shell.settle();
        outcome
    }

    fn find_places(&self) {
        let symbol = RenamedSymbol {
            name: "Cart".to_owned(),
            range: ByteOffset::new(6)..ByteOffset::new(10),
            overloads: RenameOverloads::None,
            type_file: None,
            files: Vec::new(),
        };
        let newest = self.service.rename_places_calls().len().saturating_sub(1);
        self.service.answer_rename_places_with(newest, Ok(RenamePlaces::Found(symbol)));
        self.shell.settle();
    }

    fn answer_only(&self, changes: RenameChanges) {
        self.service.answer_rename_with(self.service.rename_calls().len().saturating_sub(1), Ok(changes));
    }

    fn answer_rename(&self, changes: RenameChanges) {
        self.answer_only(changes);
        self.let_end();
    }

    fn let_end(&self) {
        let is_running = |operation: &Value| operation.get("status") == Some(&json!("running"));
        self.shell.wait_until(|own: &McpShell| {
            let operations = own.state(OPERATIONS);
            !operations.get("operations").and_then(Value::as_array).into_iter().flatten().any(is_running)
        });
        self.shell.settle();
    }

    fn cart_rename(&self) -> ChangedFile {
        let version = self.service.rename_calls().last().map_or(TextVersion::new(0), |(snapshot, ..)| snapshot.version());
        let edit = ChangedPlace { range: Utf16Place::new(6)..Utf16Place::new(10), text: "Hamper".to_owned() };
        ChangedFile { path: self.cart(), text: ChangedText::Open(version), edits: vec![edit] }
    }

    fn rename_both(&self, is_by_the_agent: bool) -> bool {
        if is_by_the_agent {
            self.rename();
        } else {
            self.rename_as_a_person();
        }
        self.find_places();
        self.answer_rename(changing(vec![self.cart_rename(), self.shelf_change()]));
        self.shell.wait_until(|_| self.is_renamed() == (true, true))
    }

    fn is_renamed(&self) -> (bool, bool) {
        let cart = CART.replace("Cart", "Hamper");
        let on_disk = fs::read_to_string(self.shelf()).unwrap_or_default();
        (self.now().document("Cart.cs").is_some_and(|(shown, _)| shown == cart), on_disk == format!("{ADDED}{SHELF}"))
    }

    fn lose(&self, loss: Loss) {
        self.shell.context.update(|app| match loss {
            Loss::Mcp => switch_mcp(app, false),
            Loss::Permission => switch_agent_permissions_off(app, &[CLOSED_FILES]),
            Loss::MovePermission => switch_agent_permissions_off(app, &[MOVE_FILES]),
            Loss::Connection => AgentConnections::end_all(app),
        });
    }

    fn ending_of(&self, outcome: Option<&RunOutcome>) -> Value {
        match outcome {
            Some(RunOutcome::Started { operation }) => operation_in(&self.shell.state(OPERATIONS), *operation),
            _ => self.ending(outcome),
        }
    }

    #[expect(clippy::expect_used, reason = "files that cannot be read must fail the test that compares them")]
    fn now(&self) -> Standing {
        self.standing().expect("the files can be read")
    }

    fn run_for_the_agent(&self, id: &str, arguments: &[(&str, &str)]) -> Option<RunOutcome> {
        let outcome = self.shell.run_as(&self.agent, id, arguments);
        self.shell.settle();
        outcome
    }
}

/// The command that types into the box.
pub(crate) const SET_NAME: &str = "edit.set-new-name";

/// The command that is Enter in the box.
pub(crate) const APPLY: &str = "edit.apply-rename";

/// The command that is Esc in the box.
pub(crate) const CANCEL: &str = "edit.cancel-rename";

/// The state with the open rename.
pub(crate) const BOX: &str = "editor.rename";

/// Works with the box in which the class of `Cart.cs` gets another name, as a person or as the agent. The answer to a command is what an agent gets, and `None`
/// for a person.
pub(crate) trait RenameBox {
    /// Runs `id` as the agent or as a person, and lets everything happen that comes of it.
    fn run_for(&self, is_by_the_agent: bool, id: &'static str, arguments: &[(&str, &str)]) -> Option<RunOutcome>;

    /// Opens the box at the class of `Cart.cs`. Its places are not known yet.
    fn open_box(&self, is_by_the_agent: bool) -> Option<RunOutcome>;

    /// Answers the newest call for the places with the one in `Cart.cs` and with one in each file of `others`, at the name of its class.
    fn find_places_in(&self, others: &[ChangedFile]);

    /// Answers the newest call for the places with the class of the open document at `file`, which has the name of the file, where `type_file` tells how the
    /// two go together, and with one place in each file of `others`.
    fn find_symbol_in(&self, file: &Path, type_file: Option<RenameTypeFile>, others: &[ChangedFile]);

    /// Opens the box, lets the places be found in `Cart.cs` and `others`, and types `Hamper`, so that the edits are asked for.
    ///
    /// # Errors
    ///
    /// Returns that the box is not open with this name, or that no edits were asked for.
    fn open_box_with(&self, is_by_the_agent: bool, others: &[ChangedFile]) -> Result<(), String>;

    /// Does what [`Self::open_box_with`] does, and answers with the changes of `Cart.cs` and `others`, which collide at `conflicts`.
    ///
    /// # Errors
    ///
    /// Returns that the box is not open with this name, or that no edits were asked for.
    fn open_answered_box(&self, is_by_the_agent: bool, others: &[ChangedFile], conflicts: Vec<RenameConflict>) -> Result<(), String>;

    /// Answers the newest call for the edits with the changes of Cart.cs and others, which collide at conflicts.
    fn answer_box(&self, others: &[ChangedFile], conflicts: Vec<RenameConflict>);

    /// Runs the command of Enter, and lets everything happen that comes of it.
    fn apply_box(&self, is_by_the_agent: bool) -> Option<RunOutcome>;

    /// Returns the open rename as a person reads it, or null when none is open.
    fn open_rename(&self) -> Value;

    /// Returns the old and the new name of the open rename and whether its files are being changed, as a person reads them, or nulls when none is open.
    fn names_in_box(&self) -> [Value; 3];
}

impl RenameBox for ActionShell {
    fn run_for(&self, is_by_the_agent: bool, id: &'static str, arguments: &[(&str, &str)]) -> Option<RunOutcome> {
        if is_by_the_agent {
            return self.run_for_the_agent(id, arguments);
        }
        self.shell.run(id, arguments);
        self.shell.settle();
        None
    }

    fn open_box(&self, is_by_the_agent: bool) -> Option<RunOutcome> {
        self.run_for(is_by_the_agent, RENAME, &[("path", &self.cart().to_string_lossy())])
    }

    fn find_places_in(&self, others: &[ChangedFile]) {
        self.find_symbol_in(&self.cart(), None, others);
    }

    fn find_symbol_in(&self, file: &Path, type_file: Option<RenameTypeFile>, others: &[ChangedFile]) {
        let name = class_of(file);
        let name_end = 6 + name.len();
        let calls = self.service.rename_places_calls();
        let version = calls.last().map_or(TextVersion::new(0), |(snapshot, _)| snapshot.version());
        let place_in = |path: &Path, text: &ChangedText, end: u32| RenamedFile {
            path: path.to_path_buf(),
            text: text.clone(),
            places: vec![RenamePlace { range: Utf16Place::new(6)..Utf16Place::new(end), kind: RenamePlaceKind::Code }],
        };
        let mut files = vec![place_in(file, &ChangedText::Open(version), u32::try_from(name_end).unwrap_or_default())];
        files.extend(others.iter().map(|other| place_in(&other.path, &other.text, 15)));
        let symbol = RenamedSymbol { name, range: ByteOffset::new(6)..ByteOffset::new(name_end), overloads: RenameOverloads::None, type_file, files };
        self.service.answer_rename_places_with(calls.len().saturating_sub(1), Ok(RenamePlaces::Found(symbol)));
        self.shell.settle();
    }

    fn open_box_with(&self, is_by_the_agent: bool, others: &[ChangedFile]) -> Result<(), String> {
        let opened = self.open_box(is_by_the_agent);
        self.find_places_in(others);
        let typed = self.run_for(is_by_the_agent, SET_NAME, &[("name", "Hamper")]);
        let state = self.open_rename();
        if text(&state, "newName") == "Hamper" && !self.service.rename_calls().is_empty() {
            Ok(())
        } else {
            Err(format!("no box with the name: {opened:?}, {typed:?}, {state}, {}", self.shell.state("shell.status-bar")))
        }
    }

    fn open_answered_box(&self, is_by_the_agent: bool, others: &[ChangedFile], conflicts: Vec<RenameConflict>) -> Result<(), String> {
        self.open_box_with(is_by_the_agent, others)?;
        self.answer_box(others, conflicts);
        Ok(())
    }

    fn answer_box(&self, others: &[ChangedFile], conflicts: Vec<RenameConflict>) {
        let files = [self.cart_rename()].into_iter().chain(others.iter().cloned()).collect();
        self.answer_only(RenameChanges::Renamed { files, conflicts, has_more_conflicts: false });
        self.shell.settle();
    }

    fn apply_box(&self, is_by_the_agent: bool) -> Option<RunOutcome> {
        let outcome = self.run_for(is_by_the_agent, APPLY, &[]);
        self.let_end();
        outcome
    }

    fn open_rename(&self) -> Value {
        self.shell.state(BOX)
    }

    fn names_in_box(&self) -> [Value; 3] {
        let state = self.open_rename();
        ["oldName", "newName", "isBeingMade"].map(|name| state.get(name).cloned().unwrap_or_default())
    }
}

/// Returns `value` with only the name of the file in each field `path`, so that what was read of two apps can be compared.
pub(crate) fn without_folders(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, field)| {
                    let file_name = field.as_str().filter(|_| name == "path").and_then(|path| Path::new(path).file_name());
                    (name.clone(), file_name.map_or_else(|| without_folders(field), |own| json!(own.to_string_lossy())))
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_folders).collect()),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => value.clone(),
    }
}

/// Returns the name of the class in the file at `file` of these tests, which is that of the file.
pub(crate) fn class_of(file: &Path) -> String {
    file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
