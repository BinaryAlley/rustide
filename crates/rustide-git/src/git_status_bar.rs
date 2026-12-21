//! What the status bar shows of the repository: the commits that only one side has, the changed files, the branch and the repository itself
//! (specs/git/status-bar.md).

use std::rc::Rc;

use gpui::{App, Entity, SharedString, WeakEntity};
use rustide_commands::{MenuCommandRow, MenuItem};
use rustide_user_interface::{GroupPlace, StatusBarGroup, StatusBarItem, StatusBarSide, register_status_bar_group, shorten_in_middle};

use crate::{
    CommitCounts, GitService, OngoingOperation, OngoingOperationKind, RepositorySnapshot,
    changes_commands::{FETCH, PULL, PUSH_REMOTE, SYNC},
    git_commands::{SHOW_BRANCH_PICKER, SHOW_REPOSITORY_PICKER, VIEW_GIT_CHANGES, VIEW_GIT_REPOSITORY},
    repository_state::RepositoryState,
};

/// The glyph of the commits that only one side has: an arrow up and one down.
pub(crate) const COMMITS_ICON: &str = "outgoing-incoming";

/// The glyph of the changed files: a pencil.
pub(crate) const CHANGED_FILES_ICON: &str = "pencil";

/// The glyph of a branch that follows none on the server.
pub(crate) const BRANCH_ICON: &str = "branch";

/// The glyph of a branch that follows one on the server: the same with a green badge.
pub(crate) const FOLLOWING_BRANCH_ICON: &str = "branch-following";

/// The glyph of the repository: an archive box.
pub(crate) const REPOSITORY_ICON: &str = "repository";

/// The glyph of a repository with a remote: the archive box with a light disc and an arrow (GITBAR-004).
pub(crate) const REPOSITORY_WITH_REMOTE_ICON: &str = "repository-with-remote";

/// How long the commits stay when the window gets narrower: they leave before the other items.
const COMMITS_PRIORITY: u32 = 10;

/// How long the changed files stay: they leave after the commits.
const CHANGED_FILES_PRIORITY: u32 = 20;

/// How long the repository stays: it leaves after the changed files.
const REPOSITORY_PRIORITY: u32 = 30;

/// How long the branch stays: it leaves last of the items of Git.
const BRANCH_PRIORITY: u32 = 40;

/// The largest number that is shown as it is (GITBAR-003).
const LARGEST_NUMBER: u64 = 99;

/// The most characters of a branch name that are shown, with the dots that stand for the rest (GITBAR-005).
const BRANCH_NAME_LENGTH: u8 = 40;

/// How many characters a commit's short id has (GITBAR-005).
const SHORT_ID_LENGTH: usize = 8;

/// Adds the items for the repository of `service` to the right end of the status bar (GITBAR-001). The pickers that the branch and repository items open are
/// registered with their commands in `branch_commands` and `repository_picker`. It does not keep `service` alive.
pub(crate) fn register_git_status_bar(app: &mut App, service: &Entity<GitService>) {
    let shown = service.downgrade();
    let items = Rc::new(move |shown_app: &App| status_bar_items(&shown, shown_app));
    let group = StatusBarGroup { id: "git.repository", side: StatusBarSide::Right, place: GroupPlace::new(100), items };
    if let Err(error) = register_status_bar_group(app, group) {
        tracing::warn!(%error, "the status bar shows nothing of Git");
    }
}

/// Returns the items for the repository of `service`, left to right, or none while there is no usable one whose state is known (GITBAR-001, GITBAR-016).
fn status_bar_items(service: &WeakEntity<GitService>, app: &App) -> Vec<StatusBarItem> {
    let Some(entity) = service.upgrade() else { return Vec::new() };
    let state = entity.read(app).state();
    let (Some(snapshot), Some(files)) = (state.snapshot(), state.counts()) else { return Vec::new() };
    let commits = snapshot.commit_counts.map(|counts| {
        StatusBarItem::new(commits_text(counts))
            .with_id("git.commits")
            .with_icon(COMMITS_ICON)
            .with_triangle()
            .with_command(VIEW_GIT_REPOSITORY)
            .with_menu(|_| commits_menu())
            .with_priority(COMMITS_PRIORITY)
            .with_tooltip(tooltip(service, |shown| shown.snapshot()?.commit_counts.map(commits_tooltip)))
    });
    let changed_files = StatusBarItem::new(shown_number(count(files.changed_files)))
        .with_id("git.changed-files")
        .with_icon(CHANGED_FILES_ICON)
        .with_command(VIEW_GIT_CHANGES)
        .with_priority(CHANGED_FILES_PRIORITY)
        .with_tooltip(tooltip(service, |shown| shown.counts().map(|counts| changed_files_tooltip(count(counts.changed_files)))));
    let branch = branch_text(snapshot).map(|text| {
        StatusBarItem::new(text)
            .with_id("git.branch")
            .with_icon(branch_icon(snapshot))
            .with_triangle()
            .with_command(SHOW_BRANCH_PICKER)
            .with_priority(BRANCH_PRIORITY)
            .with_tooltip(tooltip(service, |shown| shown.snapshot().and_then(branch_tooltip)))
    });
    let opened = service.clone();
    let repository = StatusBarItem::new(repository_text(snapshot))
        .with_id("git.repository")
        .with_icon(repository_icon(snapshot))
        .with_triangle()
        .with_command(SHOW_REPOSITORY_PICKER)
        .with_priority(REPOSITORY_PRIORITY)
        .with_tooltip(tooltip(service, |shown| shown.snapshot().map(|known| format!("Repository: {}", known.top_folder.display()))))
        .with_fill_while(move |shown_app| opened.upgrade().is_some_and(|upgraded| upgraded.read(shown_app).is_repository_picker_open()));
    [commits, Some(changed_files), branch, Some(repository)].into_iter().flatten().collect()
}

/// Returns what words a tooltip with `words` from the state of `service` at the moment it is asked, so that nothing is worded just to draw the status bar.
fn tooltip(service: &WeakEntity<GitService>, words: fn(&RepositoryState) -> Option<String>) -> impl Fn(&App) -> SharedString + 'static {
    let service = service.clone();
    move |app| service.upgrade().and_then(|entity| words(entity.read(app).state())).unwrap_or_default().into()
}

/// Returns the name of the repository of `snapshot` in one line, which the name of a folder need not be on every system.
fn repository_text(snapshot: &RepositorySnapshot) -> String {
    snapshot.name().replace(['\n', '\r'], " ")
}

/// Returns the glyph of the branch of `snapshot`. A followed branch that is gone from the server counts as none (GITBAR-004).
pub(crate) fn branch_icon(snapshot: &RepositorySnapshot) -> &'static str {
    if snapshot.followed_branch.as_ref().is_some_and(|followed| !followed.is_gone) { FOLLOWING_BRANCH_ICON } else { BRANCH_ICON }
}

/// Returns the glyph of the repository of `snapshot`: with a disc and an arrow while it has remotes (GITBAR-004).
pub(crate) fn repository_icon(snapshot: &RepositorySnapshot) -> &'static str {
    if snapshot.remotes.is_empty() { REPOSITORY_ICON } else { REPOSITORY_WITH_REMOTE_ICON }
}

/// Returns the rows of the menu that the outgoing and incoming commits open above the bar (GITBAR-012).
fn commits_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(VIEW_GIT_REPOSITORY).with_label("View All Commits")),
        MenuItem::Separator,
        MenuItem::Command(FETCH),
        MenuItem::Command(PULL),
        MenuItem::Command(PUSH_REMOTE),
        MenuItem::Command(SYNC),
    ]
}

/// Returns the name of the branch of `snapshot`, or the short id of the commit when there is none, and what is in progress there (GITBAR-002, GITBAR-005).
/// Every repository has one of the two.
fn branch_text(snapshot: &RepositorySnapshot) -> Option<String> {
    let name = match snapshot.branch.as_ref().or_else(|| rebased_branch(snapshot)) {
        Some(branch) => shorten_in_middle(branch, f32::from(BRANCH_NAME_LENGTH), |text| text.chars().map(|_| 1.0).sum()),
        None => snapshot.commit.as_ref()?.chars().take(SHORT_ID_LENGTH).collect(),
    };
    Some(name + snapshot.ongoing_operation.as_ref().map_or("", operation_text))
}

/// Returns the branch that is being rebased in `snapshot`, if one is: Git has no branch checked out meanwhile. A rebase that was started without a branch has
/// the short id of its commit there.
fn rebased_branch(snapshot: &RepositorySnapshot) -> Option<&String> {
    let operation = snapshot.ongoing_operation.as_ref()?;
    (operation.kind == OngoingOperationKind::Rebase).then_some(&operation.current)
}

/// Returns what stands behind the branch while `operation` is in progress.
const fn operation_text(operation: &OngoingOperation) -> &'static str {
    match operation.kind {
        OngoingOperationKind::Merge => " (merging)",
        OngoingOperationKind::Rebase => " (rebasing)",
        OngoingOperationKind::CherryPick => " (cherry-picking)",
        OngoingOperationKind::Revert => " (reverting)",
    }
}

/// Returns the tooltip of the branch of `snapshot`, or of the commit when there is no branch, in two lines (GITBAR-006).
fn branch_tooltip(snapshot: &RepositorySnapshot) -> Option<String> {
    let Some(branch) = &snapshot.branch else { return snapshot.commit.as_ref().map(|commit| format!("Commit: {commit}\nNot on a branch")) };
    let followed = match &snapshot.followed_branch {
        Some(followed) if followed.is_gone => format!("Follows {}, which is no longer on the server", followed.name),
        Some(followed) => format!("Follows {}", followed.name),
        None => "Not on a server yet".to_owned(),
    };
    Some(format!("Branch: {branch}\n{followed}"))
}

/// Returns `commits` as the status bar shows them, such as "3 / 0".
fn commits_text(commits: CommitCounts) -> String {
    format!("{} / {}", shown_number(commits.outgoing), shown_number(commits.incoming))
}

/// Returns the tooltip for `commits`, with the exact numbers.
fn commits_tooltip(commits: CommitCounts) -> String {
    let CommitCounts { outgoing, incoming } = commits;
    format!("{outgoing} outgoing and {incoming} incoming {}", if incoming == 1 { "commit" } else { "commits" })
}

/// Returns the tooltip for `file_count` changed files, with the exact number.
fn changed_files_tooltip(file_count: u64) -> String {
    format!("{file_count} changed {}", if file_count == 1 { "file" } else { "files" })
}

/// Returns `number` as the status bar shows it (GITBAR-003).
fn shown_number(number: u64) -> String {
    if number > LARGEST_NUMBER { format!("{LARGEST_NUMBER}+") } else { number.to_string() }
}

/// Returns `number` of files in the type that commits are counted in.
fn count(number: usize) -> u64 {
    u64::try_from(number).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/git_status_bar.rs"]
mod tests;
