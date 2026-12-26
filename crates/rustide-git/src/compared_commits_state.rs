//! The state `comparison.files`: the two commits or branches that the active tab compares, with their files (COMPARE-102).

use std::rc::Rc;

use gpui::{App, Task};
use rustide_user_interface::{FileAccess, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    CommitFile, ComparedEnd, RepositoryPath, compared_commits_access::Asker, compared_commits_commands::active_tab, compared_commits_tab::ComparedCommitsTab,
};

/// The state.
const COMPARED_FILES: &str = "comparison.files";

/// What agents read about the state.
const DESCRIPTION: &str = "The two commits or branches that the active tab compares, or null. Its list is `files`: those that differ, from firstFile on out of fileCount, by path, each with its path, its old path when it was renamed or copied, and the letter for what happened to it. A file that is closed to the agent is only { withheld: true }. base is at the left and compare at the right, each with the name of the branch (null for a commit) and its commit, author, date and message. way says what the left texts are: sinceParted, those of mergeBase, or direct, those of base. chosenFile is the file whose comparison comparison.active tells. hasMoved says that a branch is at another commit by now. view says whether a person sees the files as a tree or a list, sort by which column a list is sorted, and filter the text of the filter box with the number of files that it leaves, counting only those that are open to the agent, or null while they are counted; files has all of them, whatever is filtered. While isReading is true, the rest is from before. Parts with the same stateNumber belong together.";

/// Registers the state.
///
/// # Errors
///
/// Returns why it could not be registered.
pub(crate) fn register_compared_commits_state(app: &mut App) -> Result<(), &'static str> {
    let reader = |reader_app: &App, part: StatePart| active_tab(reader_app).map_or(Value::Null, |tab| to_json(tab.read(reader_app), part, reader_app));
    StateRegistry::register_long(app, COMPARED_FILES, DESCRIPTION, Rc::new(reader))?;
    let prepare =
        |prepare_app: &mut App| active_tab(prepare_app).map_or_else(|| Task::ready(()), |tab| tab.update(prepare_app, ComparedCommitsTab::look_for_reading));
    StateRegistry::set_preparation(app, COMPARED_FILES, Rc::new(prepare));
    Ok(())
}

/// Returns the part `part` of what the state tells of `tab` to whoever reads it.
fn to_json(tab: &ComparedCommitsTab, part: StatePart, app: &App) -> Value {
    let access = FileAccess::now(app);
    let asker = Asker { access: &access, places: tab.known_places(app) };
    let compared = tab.compared.as_deref();
    let files = compared.map_or(&[][..], |both| &both.files);
    let told = |file: &CommitFile| if tab.check(file, asker).is_ok() { file_to_json(file) } else { json!({ "withheld": true }) };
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
        "view": if tab.layout.is_list { "list" } else { "tree" },
        "sort": tab.layout.is_list.then(|| json!({ "column": tab.layout.sort.column.name(), "isAscending": tab.layout.sort.is_ascending })),
        "filter": filter_to_json(tab, app),
        "stateNumber": tab.state_number(),
        "fileCount": files.len(),
        "firstFile": part.start(),
        "files": part.read_items(files.iter().skip(part.start()).map(told)),
    })
}

/// Returns what the state tells of the filter, or null while its box is hidden and empty (GITCHANGES-082).
fn filter_to_json(tab: &ComparedCommitsTab, app: &App) -> Value {
    let filter = &tab.layout.filter;
    if !tab.is_filter_shown && filter.is_empty() {
        return Value::Null;
    }
    json!({ "text": filter.text(), "isShown": tab.is_filter_shown, "isFiltering": !filter.is_empty(), "shownCount": tab.shown_count(app) })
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
