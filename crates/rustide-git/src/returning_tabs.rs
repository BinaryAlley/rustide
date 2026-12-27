//! How the comparisons and the details of commits come back with their solution (COMPARE-016): what they are in words, and how these are opened again.

use std::{
    ops::RangeInclusive,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity, SharedString, Task, WeakEntity};
use rustide_commands::{Guarded, ReadingNeeds};
use rustide_editor_view::{ComparisonOfVersions, ComparisonWithFile};
use rustide_platform::is_same_path;
use rustide_user_interface::{ReturningTab, TabOpener, TabRestorer, file_icon, keep_waiting_tab_as, register_returning_tabs};
use rustide_workspace::{FileKind, TabWords};

use crate::{
    ComparedNames, ComparedWay, GitService,
    changes_model::shown_on_one_line,
    changes_window::short_id,
    compare_commands::{LAST_COMMIT, may_read},
    compared_commits_commands::{checked_name, compared_commits_identifier, ended, open_compared_commits},
    history_details_tab::{commit_details_identifier, open_commit_details_tab},
    index_comparison::{IndexComparison, NOT_STAGED_YET, STAGED_VERSION},
    repository_state::RepositoryState,
    tab_repository::TabRepository,
};

/// The kind of the words of a file that is compared with a version of it.
const COMPARED_FILE: &str = "git.compared-file";
/// The kind of the words of two commits or branches that are compared.
const COMPARED_COMMITS: &str = "git.compared-commits";
/// The kind of the words of the details of a commit.
const COMMIT_DETAILS: &str = "git.commit-details";

/// What the words call the top folder of the repository.
const REPOSITORY: &str = "repository";
/// What the words call the file.
const FILE: &str = "file";
/// What the words call which versions of a file are compared.
const VERSIONS: &str = "versions";
/// What the words call a commit.
const COMMIT: &str = "commit";
/// What the words have when the file did not exist any more.
const IS_DELETED: &str = "isDeleted";
/// What the words call the one at the left, or either of two commits.
const FIRST: &str = "first";
/// What the words call the other one.
const SECOND: &str = "second";
/// What the words of two branches have, and those of two commits have not: which text these are compared with.
const WAY: &str = "way";

/// How many digits the id of a commit has at least and at most.
const ID_LENGTHS: RangeInclusive<usize> = 4..=64;

/// Which versions of a file a tab compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeptComparison {
    /// The last commit with the file.
    LastCommit,
    /// The last commit with the staged version.
    Staged,
    /// What is not staged yet.
    NotStaged,
    /// The commit with this id with the version before.
    Previous(String),
}

/// Makes a tab of its words for the Git feature, or returns `None` when they make no sense.
type Restoring = fn(&WeakEntity<GitService>, &TabWords, &mut App) -> Option<ReturningTab>;

/// What opens a tab in the repository that is open.
type Opening = Result<Task<Result<(), String>>, String>;

impl KeptComparison {
    /// Returns what comes back of a comparison in which the index has part, or `None` for that of a conflict, which can be over by then.
    pub(crate) const fn of_index(comparison: IndexComparison) -> Option<Self> {
        match comparison {
            IndexComparison::CommitWithStaged => Some(Self::Staged),
            IndexComparison::NotStagedYet => Some(Self::NotStaged),
            IndexComparison::Conflict(_) => None,
        }
    }

    /// Returns what the words call it.
    const fn name(&self) -> &'static str {
        match self {
            Self::LastCommit => "lastCommit",
            Self::Staged => "staged",
            Self::NotStaged => "notStaged",
            Self::Previous(_) => "previous",
        }
    }

    /// Returns the comparison that `words` name, or `None` when they name none.
    fn from_words(words: &TabWords) -> Option<Self> {
        let simple = [Self::LastCommit, Self::Staged, Self::NotStaged].into_iter().find(|kept| words.name(VERSIONS) == Some(kept.name()));
        simple.or_else(|| {
            let previous = Self::Previous(commit_in(words)?);
            (words.name(VERSIONS) == Some(previous.name())).then_some(previous)
        })
    }

    /// Returns the words of the tab that compares the file at `file` in the repository at `top_folder` like this. `is_deleted` says that there is no file.
    pub(crate) fn to_words(&self, top_folder: &Path, file: &Path, is_deleted: bool) -> TabWords {
        let words = TabWords::new(COMPARED_FILE).with_path(REPOSITORY, top_folder).with_path(FILE, file).with_name(VERSIONS, self.name());
        let words = if is_deleted { words.with_name(IS_DELETED, true.to_string()) } else { words };
        if let Self::Previous(commit) = self { words.with_name(COMMIT, commit) } else { words }
    }

    /// Returns what the tab for the file at `file` is kept as.
    fn identifier(&self, file: &Path, is_deleted: bool, app: &mut App) -> PathBuf {
        let with_file = match self {
            Self::LastCommit => LAST_COMMIT,
            Self::NotStaged => NOT_STAGED_YET,
            Self::Staged => return ComparisonOfVersions::kept_identifier(file, STAGED_VERSION, app),
            Self::Previous(commit) => return ComparisonOfVersions::kept_identifier(file, commit, app),
        };
        if is_deleted { ComparisonWithFile::deleted_identifier(file, with_file, app) } else { ComparisonWithFile::kept_identifier(file, with_file, app) }
    }
}

/// Lets the tabs of the Git feature, which acts with `service`, come back with their solution.
pub(crate) fn register_tabs_that_return(app: &mut App, service: &Entity<GitService>) {
    let restorers: [(&'static str, Restoring); 3] =
        [(COMPARED_FILE, returning_comparison), (COMPARED_COMMITS, returning_commits), (COMMIT_DETAILS, returning_details)];
    for (kind, restore) in restorers {
        let git = service.downgrade();
        let restorer: TabRestorer = Rc::new(move |words, restore_app| restore(&git, words, restore_app));
        register_returning_tabs(app, kind, restorer);
    }
}

/// Returns the words of the tab that compares what `names` names in the repository at `top_folder`.
pub(crate) fn words_of_compared_commits(top_folder: &Path, names: &ComparedNames) -> TabWords {
    let words = TabWords::new(COMPARED_COMMITS).with_path(REPOSITORY, top_folder);
    match names {
        ComparedNames::Branches { base, compare, way } => words.with_name(FIRST, base).with_name(SECOND, compare).with_name(WAY, way.name()),
        ComparedNames::Commits([first, second]) => words.with_name(FIRST, first).with_name(SECOND, second),
    }
}

/// Returns the words of the tab with the details of the commit `id` of the repository at `top_folder`.
pub(crate) fn words_of_commit_details(top_folder: &Path, id: &str) -> TabWords {
    TabWords::new(COMMIT_DETAILS).with_path(REPOSITORY, top_folder).with_name(COMMIT, id)
}

/// Returns the tab of `words` that compares a file with a version of it.
fn returning_comparison(git: &WeakEntity<GitService>, words: &TabWords, app: &mut App) -> Option<ReturningTab> {
    let kept = KeptComparison::from_words(words)?;
    let file = words.path(FILE)?.to_path_buf();
    let title = shown_on_one_line(&format!("Diff - {}", file.file_name()?.to_string_lossy()));
    let guarded_title = match &kept {
        KeptComparison::Previous(commit) => Some(Guarded::new(format!("{title} ({})", short_id(commit)).into(), ReadingNeeds::of_closed_file())),
        KeptComparison::LastCommit | KeptComparison::Staged | KeptComparison::NotStaged => None,
    };
    let tab = ReturningTab {
        identifier: kept.identifier(&file, words.name(IS_DELETED).is_some(), app),
        title: title.into(),
        guarded_title,
        tooltip: file.display().to_string().into(),
        icon_name: "compare",
        open: opener(git, words, move |service, open_app| {
            // The file can have been deleted since the words were written, or be there again, which are two kinds of tabs.
            let is_deleted = service.read(open_app).is_deleted_now(&file);
            let [before, now] = [!is_deleted, is_deleted].map(|deleted| kept.identifier(&file, deleted, open_app));
            keep_waiting_tab_as(&before, &now, open_app);
            service.update(open_app, |known, context| known.compare_again(&kept, &file, context))
        })?,
    };
    Some(tab)
}

/// Returns the tab of `words` that compares two commits or branches. It says itself when one of them is gone.
fn returning_commits(git: &WeakEntity<GitService>, words: &TabWords, app: &mut App) -> Option<ReturningTab> {
    let [first, second] = [words.name(FIRST)?, words.name(SECOND)?].map(|name| checked_name(name).ok().filter(|checked| !checked.is_empty()));
    let (first, second) = first.zip(second)?;
    let names = match words.name(WAY) {
        Some(way) => ComparedNames::Branches { base: first, compare: second, way: ComparedWay::from_name(way)? },
        None => ComparedNames::Commits([first, second]),
    };
    let title = SharedString::from(names.title(&names.shown()));
    Some(ReturningTab {
        identifier: compared_commits_identifier(words.path(REPOSITORY)?, &names, app),
        title: title.clone(),
        guarded_title: None,
        tooltip: title,
        icon_name: "compare",
        open: opener(git, words, move |service, open_app| open_compared_commits(service, names.clone(), open_app).map(|()| Task::ready(Ok(()))))?,
    })
}

/// Returns the tab of `words` with the details of a commit.
fn returning_details(git: &WeakEntity<GitService>, words: &TabWords, app: &mut App) -> Option<ReturningTab> {
    let id = commit_in(words)?;
    let title = SharedString::from(format!("Commit {}", short_id(&id)));
    let identifier = commit_details_identifier(words.path(REPOSITORY)?, &id, app);
    Some(ReturningTab {
        icon_name: file_icon(FileKind::of_path(&identifier)),
        identifier,
        title: title.clone(),
        guarded_title: None,
        tooltip: title,
        open: opener(git, words, move |service, open_app| show_details_again(service, id.clone(), open_app))?,
    })
}

/// Finds the commit `id` in the background and opens the tab with its details, which ends with why there is none.
fn show_details_again(service: &Entity<GitService>, id: String, app: &mut App) -> Opening {
    let git = service.read(app);
    let repository = TabRepository::shown(git.state().usable_snapshot()?);
    let top_folder = repository.top_folder.clone();
    let (reader, guard, documents, known) = (git.repository_reader(), git.reading_guard(), git.documents_well(), service.downgrade());
    let finding = app.background_spawn(async move {
        may_read(&guard, &top_folder)?;
        reader.find_commit(&top_folder, &id)
    });
    Ok(app.spawn(async move |task_context| {
        let commit = finding.await?;
        task_context.update(|open_app| {
            let current = known.upgrade().ok_or_else(ended)?;
            open_commit_details_tab(&current, &documents, repository, commit, None, open_app)
        })
    }))
}

/// Returns what opens the tab of `words` with `open` once the repository of the solution was read, if that is still the one of the words. Dropping its task
/// gives it up.
fn opener(git: &WeakEntity<GitService>, words: &TabWords, open: impl Fn(&Entity<GitService>, &mut App) -> Opening + 'static) -> Option<TabOpener> {
    let (known, top_folder, open) = (git.clone(), words.path(REPOSITORY)?.to_path_buf(), Rc::new(open));
    Some(Rc::new(move |app| {
        let Some(service) = known.upgrade() else { return Task::ready(Err(ended())) };
        let reading = once_read(&service, app);
        let (later, wanted_folder, opens) = (known.clone(), top_folder.clone(), Rc::clone(&open));
        app.spawn(async move |task_context| {
            reading.await;
            let opening = task_context.update(|open_app| {
                let current = later.upgrade().ok_or_else(ended)?;
                if !is_same_path(&current.read(open_app).state().usable_snapshot()?.top_folder, &wanted_folder) {
                    return Err("This was in another repository than the one of the solution.".to_owned());
                }
                opens(&current, open_app)
            })?;
            opening.await
        })
    }))
}

/// Returns a task that ends when the repository of the solution that was opened was read for the first time, or is known to be none.
fn once_read(service: &Entity<GitService>, app: &mut App) -> Task<()> {
    let is_awaited = |git: &GitService| matches!(git.state(), RepositoryState::NoSolution | RepositoryState::Reading);
    if !is_awaited(service.read(app)) {
        return Task::ready(());
    }
    let (sender, told) = async_channel::bounded(1);
    let following = app.observe(service, move |git, observe_app| {
        if !is_awaited(git.read(observe_app)) && sender.try_send(()).is_err() {
            tracing::trace!("a tab that comes back was told already that the repository was read");
        }
    });
    app.spawn(async move |_| {
        if told.recv().await.is_err() {
            tracing::debug!("Git ended before the repository was read");
        }
        drop(following);
    })
}

/// Returns the commit that `words` name by its id, or `None` when that is no id, such as a name that Git would look up or take for an option.
fn commit_in(words: &TabWords) -> Option<String> {
    words.name(COMMIT).filter(|id| ID_LENGTHS.contains(&id.len()) && id.bytes().all(|digit| digit.is_ascii_hexdigit())).map(str::to_owned)
}
