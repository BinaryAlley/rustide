//! The state `comparison.files`: the two commits or branches that the active tab compares, with their files (COMPARE-102).

use std::rc::Rc;

use gpui::App;
use rustide_user_interface::{FileAccess, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{CommitFile, ComparedEnd, RepositoryPath, compared_commits_commands::active_tab, compared_commits_tab::ComparedCommitsTab};

/// What agents read about the state.
const DESCRIPTION: &str = "The two commits or branches that the active tab compares, or null. Its list is `files`: those that differ, from firstFile on out of fileCount, by path, each with its path, its old path when it was renamed or copied, and the letter for what happened to it. A file that is closed to the agent is only { withheld: true }. base is at the left and compare at the right, each with the name of the branch (null for a commit) and its commit, author, date and message. way says what the left texts are: sinceParted, those of mergeBase, or direct, those of base. chosenFile is the file whose comparison comparison.active tells. hasMoved says that a branch is at another commit by now. While isReading is true, the rest is from before. Parts with the same stateNumber belong together.";

/// Registers the state.
///
/// # Errors
///
/// Returns why it could not be registered.
pub(crate) fn register_compared_commits_state(app: &mut App) -> Result<(), &'static str> {
    let reader = |reader_app: &App, part: StatePart| active_tab(reader_app).map_or(Value::Null, |tab| to_json(tab.read(reader_app), part, reader_app));
    StateRegistry::register_long(app, "comparison.files", DESCRIPTION, Rc::new(reader))
}

/// Returns the part `part` of what the state tells of `tab` to whoever reads it.
fn to_json(tab: &ComparedCommitsTab, part: StatePart, app: &App) -> Value {
    let access = FileAccess::now(app);
    let compared = tab.compared.as_deref();
    let files = compared.map_or(&[][..], |both| &both.files);
    let told = |file: &CommitFile| if tab.check(file, &access).is_ok() { file_to_json(file) } else { json!({ "withheld": true }) };
    json!({
        "kind": if tab.is_of_branches() { "branches" } else { "commits" },
        "base": compared.map(|both| end_to_json(&both.base)),
        "compare": compared.map(|both| end_to_json(&both.compare)),
        "way": compared.map(|both| both.way.name()),
        "mergeBase": compared.and_then(|both| both.merge_base.as_deref()),
        "chosenFile": tab.chosen_file().map(told),
        "isReading": tab.is_reading(),
        "problem": tab.told_problem().map(String::from),
        "hasMoved": !tab.moved.is_empty(),
        "stateNumber": tab.state_number(),
        "fileCount": files.len(),
        "firstFile": part.start(),
        "files": part.read_items(files.iter().skip(part.start()).map(told)),
    })
}

/// Returns what the state tells of `file`.
fn file_to_json(file: &CommitFile) -> Value {
    json!({ "path": file.path.to_text(), "oldPath": file.old_path.as_ref().map(RepositoryPath::to_text), "letter": file.letter() })
}

/// Returns what the state tells of `end`.
fn end_to_json(end: &ComparedEnd) -> Value {
    json!({
        "name": end.branch_name(),
        "commit": end.commit.id,
        "author": end.commit.author.name,
        "date": end.commit.author_date,
        "message": end.commit.message,
    })
}
