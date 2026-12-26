//! The [`ReferenceForm`] type.

use std::path::{Path, PathBuf};

use gpui::{App, Task};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{FileAccess, ListRows as _, ModalDialog, StatePart};
use rustide_workspace::SolutionSession;
use serde_json::{Value, json};

use crate::{
    reference_change::{NOT_CHANGED, ReferenceChange},
    reference_facts::ReferenceFacts,
    reference_rows::{OtherProject, ReferenceRows},
};

/// What stands in the place of the rows when the solution has one project only.
const NO_OTHER_PROJECT: &str = "The solution has no other project.";

/// What an agent reads beside the text that somebody else has typed in the search box, while the dialog lists a project that it may not use (REFS-056).
const SEARCH_WITHHELD: &str = "The text in the search box is not shown, because it can name a project outside the folders AI agents may use.";

/// What the open dialog for references is about, with or without a window (REFS-001 to REFS-006, REFS-051). Its window only draws it.
#[derive(Debug)]
pub(crate) struct ReferenceForm {
    /// The project whose references are changed.
    project: OtherProject,
    /// The rows.
    rows: ReferenceRows,
    /// The version of the solution that was looked up last, or `None` before that.
    version: Option<u64>,
    /// The text in the search box.
    search_text: String,
    /// Who has typed that.
    searcher: CommandOrigin,
    /// Why the project file could not be changed.
    message: Option<String>,
    /// The project files that this names, so that an agent reads it only when it may use them all.
    message_files: Vec<PathBuf>,
    /// The task that finds out what the disk and the other projects say, while one does.
    look_up: Option<Task<()>>,
    /// The dialog's window, if there is a main window that it can open over.
    window: Option<ModalDialog>,
}

impl ReferenceForm {
    /// Creates the form for the references of `project`, with what `session` knows.
    pub(crate) fn new(project: OtherProject, session: &SolutionSession, window: Option<ModalDialog>) -> Self {
        let facts = ReferenceFacts::of_session(session, &project.path);
        let rows = ReferenceRows::new(&facts);
        Self {
            project,
            rows,
            version: None,
            search_text: String::new(),
            searcher: CommandOrigin::Rustide,
            message: None,
            message_files: Vec::new(),
            look_up: None,
            window,
        }
    }

    /// Returns the project whose references are changed.
    pub(crate) const fn project(&self) -> &OtherProject {
        &self.project
    }

    /// Returns the rows.
    pub(crate) const fn rows(&self) -> &ReferenceRows {
        &self.rows
    }

    /// Returns the text in the search box.
    pub(crate) fn search_text(&self) -> &str {
        &self.search_text
    }

    /// Returns why the project file could not be changed, if that is so.
    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Returns what stands in the place of the rows, when there are none.
    pub(crate) fn rows_message(&self) -> Option<String> {
        self.message_for(self.rows.row_count())
    }

    /// Returns what stands in the place of the rows for whoever sees `row_count` of them.
    fn message_for(&self, row_count: usize) -> Option<String> {
        if row_count > 0 {
            None
        } else if self.search_text.trim().is_empty() {
            Some(NO_OTHER_PROJECT.to_owned())
        } else {
            Some(format!("No project has \"{}\" in its name.", self.search_text.trim()))
        }
    }

    /// Returns whether the disk and the other projects are to be asked about the solution with the version `version`: that was not done, and nobody is being
    /// asked now, which is followed by the next look.
    pub(crate) fn wants_look_up(&self, version: u64) -> bool {
        self.look_up.is_none() && self.version != Some(version)
    }

    /// Keeps `look_up`, which finds out what the disk and the other projects say.
    pub(crate) fn follow_look_up(&mut self, look_up: Task<()>) {
        self.look_up = Some(look_up);
    }

    /// Takes over what was found out.
    pub(crate) fn take_facts(&mut self, facts: ReferenceFacts) {
        self.look_up = None;
        self.version = Some(facts.version);
        self.rows.follow(&facts, &self.search_text);
        if self.message.is_none() {
            self.message = facts.problem;
            self.message_files = vec![self.project.path.clone()];
        }
    }

    /// Searches for `text`, which `searcher` has typed.
    pub(crate) fn search(&mut self, text: &str, searcher: CommandOrigin) {
        self.searcher = searcher;
        text.clone_into(&mut self.search_text);
        self.rows.search(text);
    }

    /// Turns the check of the row `key` over, for whoever has `access`.
    ///
    /// # Errors
    ///
    /// Returns why it stays as it is.
    pub(crate) fn toggle(&mut self, key: usize, access: &FileAccess) -> Result<(), String> {
        if let Some(blocked) = self.rows.blocked(key) {
            return Err(blocked.text(|path| access.check(path, None).is_ok()));
        }
        self.rows.toggle(key);
        self.message = None;
        Ok(())
    }

    /// Returns what OK changes, which may be nothing.
    pub(crate) fn change(&self) -> ReferenceChange {
        let (added, removed) = (self.rows.changed(true), self.rows.changed(false));
        ReferenceChange { project: self.project.path.clone(), added, removed, is_from_dialog: true }
    }

    /// Shows `message`, which names the projects `named`, and keeps the checks (REFS-013). An agent reads it only when it may use them all.
    pub(crate) fn refuse(&mut self, message: String, named: Vec<PathBuf>) {
        self.message = Some(message);
        self.message_files = named;
    }

    /// Closes the dialog's window, if it has one.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }

    /// Returns the dialog as state for `reader`, who has `access`, with the rows of `part`, of which `selected` is selected (REFS-051). A project that they may
    /// not use has neither name nor path there, and is left out while a search would tell something about its name (REFS-052). While there is one, they read
    /// only the search text that they have typed themselves (REFS-056).
    pub(crate) fn to_json(&self, part: StatePart, selected: Option<usize>, (reader, access): (CommandOrigin, &FileAccess)) -> Value {
        let is_searching = !self.search_text.trim().is_empty();
        let refusal = |path: &Path| access.check(path, None).err();
        let all = (0..self.rows.row_count()).filter_map(|position| self.rows.key_at(position));
        let is_told =
            |key: &usize| access.is_unrestricted() || !is_searching || self.rows.project(*key).is_some_and(|project| refusal(&project.path).is_none());
        let keys: Vec<usize> = all.filter(is_told).collect();
        let row = |key: usize| {
            let project = self.rows.project(key);
            let withheld = project.and_then(|project| refusal(&project.path));
            let shown = project.filter(|_| withheld.is_none());
            let reason = shown.and_then(|_| self.rows.blocked(key)).map(|blocked| blocked.text(|path| refusal(path).is_none()));
            let mut row = json!({
                "name": shown.map(|other| &other.name),
                "path": shown.map(|other| &other.path),
                "isChecked": self.rows.is_checked(key),
                "isEnabled": withheld.is_none() && reason.is_none(),
                "reason": reason,
                "isSelected": selected == Some(key),
            });
            if let (Some(refused), Some(fields)) = (withheld, row.as_object_mut()) {
                fields.insert("withheld".to_owned(), Value::String(refused));
            }
            row
        };
        let own = Some(&self.project).filter(|project| refusal(&project.path).is_none());
        let is_message_told = own.is_some() && self.message_files.iter().all(|path| refusal(path).is_none());
        let path_of = |key: usize| self.rows.project(key).map(|project| &project.path).filter(|path| refusal(path).is_none());
        let is_search_told = !is_searching || self.searcher == reader || self.rows.listed().all(|project| refusal(&project.path).is_none());
        let mut state = json!({
            "project": own.map(|project| &project.name),
            "projectPath": own.map(|project| &project.path),
            "searchText": Some(&self.search_text).filter(|_| is_search_told),
            "rows": part.read_items(keys.iter().skip(part.start()).map(|key| row(*key))),
            "firstRow": part.start(),
            "rowCount": keys.len(),
            "rowsMessage": self.message_for(keys.len()).filter(|_| is_search_told),
            "selectedReference": selected.and_then(path_of).map(PathBuf::as_path),
            "message": self.message.as_deref().map(|message| if is_message_told { message } else { NOT_CHANGED }),
        });
        if let Some(fields) = state.as_object_mut().filter(|_| !is_search_told) {
            fields.insert("withheld".to_owned(), SEARCH_WITHHELD.into());
        }
        state
    }
}
