//! The [`ComparedCommitsTab`] type: two commits or two branches in a tab, with the files in which they differ and the comparison of one of them (COMPARE-073 to
//! COMPARE-077).

use std::{
    cell::RefCell,
    collections::HashSet,
    fmt, mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyView, App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable, ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window,
    point, px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, MenuItem};
use rustide_editor_view::{ComparedFileList, ComparedVersion, ComparisonDocument, ComparisonOfVersions, EarlierText, StepDirection, StepUnderWay, VersionName};
use rustide_text::{ComparedSide, EncodingDetection};
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, DocumentEntry, DocumentView, DocumentVisibility, FileAccess, ListScrollBar, MenuPopup, MenuPopupEvent,
    SecondView, SettingsRegistry, SystemEncoding, TextField, TextFieldEvent, TextPart, ToolbarButtonBounds, TreeView, TreeViewEvent, drop_in_background,
    to_pixels,
};
use rustide_workspace::TabWords;

use crate::{
    ChangeKind, CommitFile, ComparedCommits, ComparedNames, ComparedWay, GitService, RepositoryPath, RepositoryReader,
    agent_paths::{CHOSEN_OTHERWISE, NO_SUCH_NAME, follow_as_operation, reason_naming_file},
    changes_filter::ChangesFilter,
    changes_rows::absolute_os_path,
    commit_file_tree::CommitFileTree,
    commit_files_state::told_reason,
    compare_commands::{CommittedReading, MISSING_VERSION, may_read},
    compared_commits_access::{Asker, FollowedFiles, FollowedPlaces},
    compared_commits_commands::{CHOOSE_COMPARED_FILE, SORT_COMPARED_FILES, TOGGLE_COMPARED_FOLDER, compared_files_menu},
    compared_files_layout::{ArrangedFiles, ComparedFilesLayout},
    files_section::{list_columns, menu_width, new_filter_field},
    git_settings::{CHANGES_FILTER_SHOWN, CHANGES_LIST_VIEW},
    history_window::short_id,
    reading_guard::ReadingGuard,
    returning_tabs::words_of_compared_commits,
};

/// What is said when there is no file to go on to.
const NO_OTHER_FILE: &str = "There is no other file to compare.";

/// What an agent is told that went on to another file when that was given up before it was known which one.
const STEP_GIVEN_UP: &str = "Another file was chosen meanwhile, or the tab was closed.";

/// Both versions of a file, or the sentence that says why they are not compared.
type ReadVersions = Result<ComparisonOfVersions, String>;

/// Both ends that were read, with what belongs to their files.
struct ArrangedComparison {
    /// Both ends and their files.
    compared: ComparedCommits,
    /// The files as the tab shows them.
    arranged: ArrangedFiles,
    /// Where the paths of the files lead, when they were read for an agent, which is shown only a file that it may read.
    places: Option<Arc<FollowedPlaces>>,
}

/// Two commits or two branches in a tab.
pub(crate) struct ComparedCommitsTab {
    /// The Git feature, which tells when something in the repository changed.
    service: WeakEntity<GitService>,
    /// What reads the repository.
    reader: Arc<dyn RepositoryReader>,
    /// What says whether the repository may be read.
    guard: Arc<ReadingGuard>,
    /// The top folder of the repository.
    top_folder: PathBuf,
    /// What is compared.
    pub(crate) names: ComparedNames,
    /// The identifier under which the document well keeps the tab.
    path: PathBuf,
    /// The focus handle of the tab, which is that of the tree.
    focus_handle: FocusHandle,
    /// Both ends and their files, once they were read.
    pub(crate) compared: Option<Arc<ComparedCommits>>,
    /// Why they could not be read.
    pub(crate) problem: Option<SharedString>,
    /// The read of both ends that is under way. Dropping it ends it.
    reading: Option<Task<()>>,
    /// Where the paths of the files were found to lead, for agents.
    followed: FollowedFiles,
    /// The look that finds that out for all agents, after both ends were read.
    following: Option<Task<()>>,
    /// How the files are wanted to be shown.
    pub(crate) layout: ComparedFilesLayout,
    /// The files as they are shown, which follow the layout once they were arranged in the background.
    arranged: Arc<ArrangedFiles>,
    /// What arranges the files anew after the layout has changed.
    arranging: Option<Task<()>>,
    /// Whether the filter box is shown.
    pub(crate) is_filter_shown: bool,
    /// The filter box.
    pub(crate) filter_field: Entity<TextField>,
    /// Whether the filter box gets the keyboard when it is drawn next.
    wants_filter_focus: bool,
    /// The "..." menu of the files while it is open, and what notices that it closes.
    pub(crate) menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The tree of files.
    pub(crate) tree: Entity<TreeView>,
    /// The file that is chosen.
    chosen: Option<RepositoryPath>,
    /// The files that were shown since the tab was opened, whose names are dimmed. The tree reads it as it draws.
    opened: Rc<RefCell<HashSet<RepositoryPath>>>,
    /// What is shown of the chosen file, or of the one before while that is read.
    pub(crate) shown: ShownFile,
    /// The read of the chosen file that is under way.
    reading_file: Option<Task<()>>,
    /// What looks which file is the next one for an agent. Until that is known, the one before stays chosen.
    checking_file: Option<Task<()>>,
    /// The operation of an agent that has chosen a file, while it is looked up whether it may use that one. Until that is known, the one before stays chosen.
    choosing: Option<u64>,
    /// The next file, read ahead, or being read.
    ahead: Option<ReadAhead>,
    /// The branches that are at another commit by now, by the names people know.
    pub(crate) moved: Vec<String>,
    /// What looks whether a branch has moved, with the number of the read of the repository after which it looks.
    looking: Option<(u64, Task<()>)>,
    /// The comparison that was drawn last, when another one has taken its place since: if it had the keyboard, that one gets it.
    replaced: Option<Entity<ComparisonDocument>>,
    /// Whether the comparison gets the keyboard when it is drawn next.
    wants_text_focus: bool,
    /// Whether the tab is on screen.
    visibility: DocumentVisibility,
    /// How far the messages of both commits are scrolled, the one at the left first.
    pub(crate) message_scrolls: [ScrollHandle; 2],
    /// The scroll bar of the message of the commit at the left.
    pub(crate) base_message_bar: ListScrollBar,
    /// The scroll bar of the message of the commit at the right.
    pub(crate) compare_message_bar: ListScrollBar,
    /// A number that grows with everything that the state tells.
    state_number: u64,
    /// Follow the tree, the Git feature, the filter box and the settings.
    _subscriptions: [Subscription; 4],
}

/// What stands in the place of the comparison.
#[derive(Debug, Clone)]
pub(crate) enum ShownFile {
    /// Nothing, because nothing is read yet or there is no file.
    Nothing,
    /// The comparison of a file.
    Comparison(Entity<ComparisonDocument>),
    /// Why a file is not compared.
    Sentence(SharedString),
}

/// A file that is read before it is chosen.
struct ReadAhead {
    /// The file.
    path: RepositoryPath,
    /// Its versions, once they were read.
    versions: Option<ReadVersions>,
    /// The read, which ends with this.
    _reading: Task<()>,
}

/// The files of a tab, from which its comparison goes on to the next one (COMPARE-041).
struct FilesOfTab(WeakEntity<ComparedCommitsTab>);

/// What an agent is told in place of why both ends could not be read.
const NOT_COMPARED: &str = "Git could not compare these two.";

/// What it takes to read both versions of a file in the background.
struct WantedVersions {
    /// What reads the repository.
    reader: Arc<dyn RepositoryReader>,
    /// What says whether the repository may be read.
    guard: Arc<ReadingGuard>,
    /// The top folder of the repository.
    top_folder: PathBuf,
    /// The commits, the one at the left first.
    commits: [String; 2],
    /// The file.
    file: CommitFile,
    /// The full path that it has in each of them.
    paths: [PathBuf; 2],
    /// How the encoding of its texts is found.
    detection: EncodingDetection,
}

impl ComparedCommitsTab {
    /// Creates the tab that is kept as `path` for what `names` names in the repository of `service`, and reads that on behalf of whoever runs the command.
    pub(crate) fn new(service: &Entity<GitService>, top_folder: PathBuf, names: ComparedNames, path: PathBuf, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let tree = new_tree(focus_handle.clone(), context);
        let filter_field = new_filter_field(context);
        let subscriptions = [
            context.subscribe(&tree, |this, _, event, event_context| this.follow_tree(event, event_context)),
            context.observe(service, |this, git, git_context| this.follow_repository(&git, git_context)),
            context.subscribe(&filter_field, |this, _, event, event_context| this.follow_filter_field(event, event_context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
        ];
        let git = service.read(context);
        let mut tab = Self {
            service: service.downgrade(),
            reader: git.repository_reader(),
            guard: git.reading_guard(),
            top_folder,
            names,
            path,
            focus_handle,
            compared: None,
            problem: None,
            reading: None,
            followed: FollowedFiles::default(),
            following: None,
            layout: ComparedFilesLayout { is_list: SettingsRegistry::get(context, &CHANGES_LIST_VIEW), ..ComparedFilesLayout::default() },
            arranged: Arc::default(),
            arranging: None,
            is_filter_shown: SettingsRegistry::get(context, &CHANGES_FILTER_SHOWN),
            filter_field,
            wants_filter_focus: false,
            menu: None,
            tree,
            chosen: None,
            opened: Rc::default(),
            shown: ShownFile::Nothing,
            reading_file: None,
            checking_file: None,
            choosing: None,
            ahead: None,
            moved: Vec::new(),
            looking: None,
            replaced: None,
            wants_text_focus: false,
            visibility: DocumentVisibility::Hidden,
            message_scrolls: [ScrollHandle::new(), ScrollHandle::new()],
            base_message_bar: ListScrollBar::default(),
            compare_message_bar: ListScrollBar::default(),
            state_number: 0,
            _subscriptions: subscriptions,
        };
        tab.read(context);
        tab
    }

    /// Returns whether two branches are compared, and not two commits.
    pub(crate) const fn is_of_branches(&self) -> bool {
        matches!(self.names, ComparedNames::Branches { .. })
    }

    /// Returns whether both ends or the chosen file are being read.
    pub(crate) const fn is_reading(&self) -> bool {
        self.reading.is_some() || self.reading_file.is_some() || self.checking_file.is_some() || self.choosing.is_some()
    }

    /// Returns the number that parts of the state with the same content have.
    pub(crate) const fn state_number(&self) -> u64 {
        self.state_number
    }

    /// Returns the chosen file.
    pub(crate) fn chosen_file(&self) -> Option<&CommitFile> {
        self.file(self.chosen.as_ref()?)
    }

    /// Returns the top folder of the repository that the tab belongs to.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns why no file is compared, if there is a reason, as whoever reads the state now is told it (GITBASE-104).
    pub(crate) fn told_problem(&self, app: &App) -> Option<&str> {
        let of_file = || if let ShownFile::Sentence(sentence) = &self.shown { Some(sentence.as_ref()) } else { None };
        told_reason(self.problem.as_deref(), NOT_COMPARED, app).or_else(of_file)
    }

    /// Returns where the paths of the files lead as far as that is known for whoever asks right now.
    pub(crate) fn known_places(&self, app: &App) -> Option<&FollowedPlaces> {
        self.followed.known_to(CommandDispatcher::origin(app)).map(AsRef::as_ref)
    }

    /// Returns how many files the filter leaves, of those that are open to whoever asks right now. It is `None` without a filter and while they are counted
    /// (COMPARE-102, COMPARE-105).
    pub(crate) fn shown_count(&self, app: &App) -> Option<usize> {
        if self.layout.filter.is_empty() {
            return None;
        }
        if FileAccess::now(app).is_unrestricted() {
            return (self.arranged.layout.filter == self.layout.filter).then_some(self.arranged.shown_count);
        }
        self.followed.count_for(CommandDispatcher::origin(app), &self.layout.filter)
    }

    /// Returns the heading of the files, with their number (COMPARE-078). While they are filtered anew, the number is that of before.
    pub(crate) fn files_heading(&self) -> Option<String> {
        let count = self.compared.as_ref()?.files.len();
        Some(if self.layout.filter.is_empty() { format!("Changes ({count})") } else { format!("Changes ({} of {count})", self.arranged.shown_count) })
    }

    /// Finds out in the background where the paths of the files lead now, for the reading of an agent that follows: a link can lead elsewhere at any time.
    /// Until the look has ended, the files are withheld from it. Dropping the task gives the look up.
    pub(crate) fn look_for_reading(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        if access.is_unrestricted() || self.compared.is_none() {
            return Task::ready(());
        }
        let asker = CommandDispatcher::origin(context);
        let before = self.followed.known_to(asker).cloned();
        self.followed.begin(asker, |known| AgentConnections::has_ended(context, known));
        self.look(asker, access, before, context)
    }

    /// Follows the paths of the files in the background, as far as whoever `access` belongs to may name them, and keeps for `asker` where they lead. `before`
    /// is what was known until now.
    fn look(&self, asker: CommandOrigin, access: FileAccess, before: Option<Arc<FollowedPlaces>>, context: &Context<'_, Self>) -> Task<()> {
        let Some(compared) = self.compared.clone() else { return Task::ready(()) };
        let (top_folder, followed, filter) = (self.top_folder.clone(), Arc::clone(&compared), self.layout.filter.clone());
        let finding = context.background_spawn(async move {
            let places = FollowedPlaces::of(&top_folder, &followed.files, &access);
            let is_as_before = before.is_some_and(|known| known.is_same_as(&places));
            // Only for the agent itself: what is counted for a person counts the files that are closed to an agent too (COMPARE-105).
            let is_counted = !access.is_unrestricted() && !filter.is_empty();
            let count = is_counted.then(|| Asker { access: &access, places: Some(&places) }.count_left(&top_folder, &followed.files, &filter));
            (Arc::new(places), is_as_before, count.map(|left| (filter, left)))
        });
        context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let (places, is_as_before, count) = finding.await;
            let kept = tab.update(task_context, |this, update_context| {
                // Other files can be compared by now, and those have a look of their own.
                if !this.compared.as_ref().is_some_and(|now| Arc::ptr_eq(now, &compared)) {
                    return;
                }
                this.followed.keep(asker, places);
                if let Some((counted, left)) = count {
                    this.followed.keep_count(asker, counted, left);
                }
                if !is_as_before {
                    this.tell(update_context);
                }
            });
            tracing::trace!(is_there = kept.is_ok(), "the paths of the files of two commits were followed");
        })
    }

    /// Returns whether `asker` may be told of `file` and use it, by both its paths (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns the sentence that an agent gets.
    pub(crate) fn check(&self, file: &CommitFile, asker: Asker<'_>) -> Result<(), String> {
        asker.check_file(&self.top_folder, file)
    }

    /// Returns where the file or folder at `path` lies, when whoever `access` belongs to may name it as far as that is known. An agent may name none whose
    /// place cannot be told.
    ///
    /// # Errors
    ///
    /// Returns the sentence that an agent gets.
    fn check_named(&self, path: &RepositoryPath, access: &FileAccess, app: &App) -> Result<Option<PathBuf>, String> {
        let asker = Asker { access, places: self.known_places(app) };
        match absolute_os_path(&self.top_folder, path) {
            Some(named) => asker.check_named(&named).map(|()| Some(named)),
            None if access.is_unrestricted() => Ok(None),
            None => Err(NO_SUCH_NAME.to_owned()),
        }
    }

    /// Returns whether the tab compares the same two that `names` names, in either order, in the repository at `top_folder`.
    pub(crate) fn is_of(&self, top_folder: &Path, names: &ComparedNames) -> bool {
        let is_same = |one: [&String; 2], other: [&String; 2]| {
            let [first, second] = other;
            one == other || one == [second, first]
        };
        self.top_folder == top_folder
            && match (&self.names, names) {
                (ComparedNames::Branches { base, compare, .. }, ComparedNames::Branches { base: other_base, compare: other_compare, .. }) => {
                    is_same([base, compare], [other_base, other_compare])
                }
                (ComparedNames::Commits(ids), ComparedNames::Commits(others)) => is_same(ids.each_ref(), others.each_ref()),
                (ComparedNames::Branches { .. }, ComparedNames::Commits(_)) | (ComparedNames::Commits(_), ComparedNames::Branches { .. }) => false,
            }
    }

    /// Compares what `names` names from now on, read anew. What is shown stays until that is there.
    pub(crate) fn compare(&mut self, names: ComparedNames, context: &mut Context<'_, Self>) {
        self.names = names;
        self.read(context);
    }

    /// Exchanges both branches (COMPARE-073).
    ///
    /// # Errors
    ///
    /// Returns that these are no branches.
    pub(crate) fn switch_branches(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let ComparedNames::Branches { base, compare, way } = self.names.clone() else {
            return Err("Two commits are compared from the older one to the newer one.".to_owned());
        };
        self.compare(ComparedNames::Branches { base: compare, compare: base, way }, context);
        Ok(())
    }

    /// Compares the branches the way `way` (COMPARE-074).
    ///
    /// # Errors
    ///
    /// Returns why that cannot be: these are no branches, or they have no commit in common.
    pub(crate) fn set_way(&mut self, way: ComparedWay, context: &mut Context<'_, Self>) -> Result<(), String> {
        let ComparedNames::Branches { base, compare, .. } = self.names.clone() else {
            return Err("Two commits are always compared directly.".to_owned());
        };
        if !self.can_choose_way() {
            return Err("These branches have no commit in common.".to_owned());
        }
        self.compare(ComparedNames::Branches { base, compare, way }, context);
        Ok(())
    }

    /// Returns whether it can be chosen which text the branches are compared with.
    pub(crate) fn can_choose_way(&self) -> bool {
        self.is_of_branches() && self.compared.as_ref().is_some_and(|compared| compared.merge_base.is_some())
    }

    /// Returns whether there is a reason to read both ends anew: a branch has moved, or they could not be read.
    pub(crate) const fn can_read_anew(&self) -> bool {
        !self.moved.is_empty() || self.problem.is_some()
    }

    /// Returns why both ends could not be read the last time, if so. What was read before stays then.
    pub(crate) const fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// Reads both ends anew, because a branch has moved (COMPARE-077) or they could not be read (COMPARE-073).
    ///
    /// # Errors
    ///
    /// Returns that neither is so.
    pub(crate) fn compare_newest(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.can_read_anew() {
            return Err("Neither branch has moved.".to_owned());
        }
        self.read(context);
        Ok(())
    }

    /// Shows the comparison of the file at `path`, once it is read, on behalf of whoever runs the command (COMPARE-075). For an agent it is looked up first
    /// where the paths lead, and only then whether the file differs, so the number of an operation is returned (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the file by its name, or it does not differ.
    pub(crate) fn choose(&mut self, path: &RepositoryPath, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let access = FileAccess::now(context);
        // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
        self.check_named(path, &access, context)?;
        let file = self.file(path).cloned();
        if access.is_unrestricted() {
            let Some(known) = file else { return Err(reason_naming_file(not_among_files(path), context)) };
            self.show(&known, StepDirection::Next, context);
            return Ok(None);
        }
        let before = file.as_ref().and_then(|known| known.old_path.as_ref());
        let paths = [before, Some(path)].into_iter().flatten().map(|place| self.check_named(place, &access, context));
        let named = paths.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
        // A link can lead elsewhere since somebody looked. What is shown stays until it is known that the agent may use the file, and until then it is not told
        // whether the file differs (MCPOPTIONS-062).
        self.checking_file = None;
        let wanted = path.clone();
        self.choosing = Some(follow_as_operation(named, access, context, move |this, operation, checked, update_context| {
            let is_wanted = this.choosing.take_if(|latest| *latest == operation).is_some();
            this.tell(update_context);
            checked?;
            if !is_wanted {
                return Err(CHOSEN_OTHERWISE.to_owned());
            }
            let known = this.file(&wanted).cloned().ok_or_else(|| not_among_files(&wanted))?;
            this.show(&known, StepDirection::Next, update_context);
            Ok(())
        }));
        self.tell(context);
        Ok(self.choosing)
    }

    /// Returns the nearest file in `direction` from the chosen one, in the order that is shown, that can be compared for whoever asks right now. A file that is
    /// not shown counts with the place that it would have (COMPARE-041, COMPARE-078). While nobody has looked for an agent where the paths lead, their names
    /// decide.
    fn neighbor(&self, direction: StepDirection, app: &App) -> Option<&CommitFile> {
        let access = FileAccess::now(app);
        let places = self.known_places(app);
        let is_shown_for = |file: &&CommitFile| {
            let is_open_by_name = |path: &RepositoryPath| absolute_os_path(&self.top_folder, path).is_some_and(|named| access.check(&named, None).is_ok());
            is_open_by_name(&file.path)
                && file.old_path.as_ref().is_none_or(is_open_by_name)
                && (places.is_none() || self.check(file, Asker { access: &access, places }).is_ok())
        };
        let nearest = self.arranged.nearest(self.chosen.as_ref()?, direction, |path| self.file(path).as_ref().is_some_and(is_shown_for))?;
        self.file(nearest)
    }

    /// Shows the comparison of the nearest file in `direction`, once it is read, on behalf of whoever runs the command (COMPARE-041). For an agent it is looked
    /// up first where the paths lead; what ends when that is done is returned (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn go_on(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<Option<StepUnderWay>, String> {
        let access = FileAccess::now(context);
        let file = self.neighbor(direction, context).cloned().ok_or_else(|| NO_OTHER_FILE.to_owned())?;
        if access.is_unrestricted() {
            self.show(&file, direction, context);
            return Ok(None);
        }
        // A link can lead elsewhere since somebody looked, and then the file is passed over as others are that are closed to the agent.
        let asker = CommandDispatcher::origin(context);
        let looking = self.look(asker, access, self.followed.known_to(asker).cloned(), context);
        self.choosing = None;
        // The end of the look is told through a channel, so that whoever waits for it learns also that the look was given up.
        let (ended, end) = async_channel::bounded(1);
        self.checking_file = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            looking.await;
            let gone_on = task_context.update(|app| {
                CommandDispatcher::run_for(app, asker, |origin_app| {
                    tab.update(origin_app, |this, update_context| {
                        this.checking_file = None;
                        let next = this.neighbor(direction, update_context).cloned();
                        if let Some(next) = &next {
                            this.show(next, direction, update_context);
                        }
                        this.tell(update_context);
                        let is_awaited = ended.try_send(next.map(drop).ok_or_else(|| NO_OTHER_FILE.to_owned())).is_ok();
                        tracing::trace!(is_awaited, "it is known which file comes next");
                    })
                })
            });
            tracing::trace!(is_there = gone_on.is_ok(), "an agent went on to another file of two commits");
        }));
        self.tell(context);
        Ok(Some(context.background_spawn(async move { end.recv().await.unwrap_or_else(|_| Err(STEP_GIVEN_UP.to_owned())) })))
    }

    /// Collapses or expands the folder at `path`. For an agent it is looked up first where the path leads, and only then whether there is such a folder, so the
    /// number of an operation is returned (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not: an agent may not use the folder by its name, there is no such folder, or a list is shown.
    pub(crate) fn toggle_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let access = FileAccess::now(context);
        // First, so that nothing else is said about a folder outside (MCPOPTIONS-062).
        let named = self.check_named(&RepositoryPath::from_bytes(path.as_bytes().to_vec()), &access, context)?;
        if access.is_unrestricted() {
            return self.toggle_shown_folder(path, context).map(|()| None);
        }
        let folder = path.to_owned();
        Ok(Some(follow_as_operation(named.into_iter().collect(), access, context, move |this, _, checked, update_context| {
            checked?;
            this.toggle_shown_folder(&folder, update_context)
        })))
    }

    /// Collapses or expands the folder at `path`, which may be used.
    ///
    /// # Errors
    ///
    /// Returns that there is no such folder, or that a list is shown. Whether the filter leaves the folder is not said, because that could tell an agent the
    /// name of a file that is withheld from it (COMPARE-105).
    fn toggle_shown_folder(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.layout.is_list {
            return Err("The files are shown as a list, which has no folders.".to_owned());
        }
        let known = self.compared.as_ref().and_then(|compared| CommitFileTree::key_of_folder(&compared.files, path));
        self.layout.toggle_folder(known.ok_or_else(|| "There is no such folder among the files that differ.".to_owned())?);
        self.arrange(context);
        Ok(())
    }

    /// Arranges the files in the background as the layout says now. What is shown stays until then.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        self.tell(context);
        let Some(compared) = self.compared.clone() else { return };
        let layout = self.layout.clone();
        let building = context.background_spawn(async move { ArrangedFiles::new(&compared.files, layout) });
        self.arranging = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let arranged = building.await;
            let taken = tab.update(task_context, |this, update_context| {
                this.arranging = None;
                this.show_files(arranged, update_context);
            });
            tracing::trace!(is_there = taken.is_ok(), "the files of a comparison were arranged");
        }));
    }

    /// Follows the settings that the tab shares with the Git Changes window (COMPARE-078).
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let is_list = SettingsRegistry::get(context, &CHANGES_LIST_VIEW);
        if self.layout.is_list != is_list {
            self.layout.is_list = is_list;
            self.arrange(context);
        }
        self.show_filter(SettingsRegistry::get(context, &CHANGES_FILTER_SHOWN), context);
    }

    /// Shows the filter box, or hides it with its text.
    fn show_filter(&mut self, is_shown: bool, context: &mut Context<'_, Self>) {
        if self.is_filter_shown == is_shown {
            return;
        }
        self.is_filter_shown = is_shown;
        if !is_shown {
            self.wants_filter_focus = false;
            self.filter_by("", context);
        }
        self.tell(context);
    }

    /// Shows or hides the filter box, here and in the Git Changes window. For a person it gets the keyboard (COMPARE-078).
    pub(crate) fn toggle_filter(&mut self, context: &mut Context<'_, Self>) {
        let is_shown = !self.is_filter_shown;
        self.show_filter(is_shown, context);
        self.wants_filter_focus = is_shown && !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_));
        SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, is_shown);
    }

    /// Shows only the files whose name or folder contains `text`, and the box with it unless that is empty.
    pub(crate) fn set_filter(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if !text.is_empty() && !self.is_filter_shown {
            self.show_filter(true, context);
            SettingsRegistry::set(context, &CHANGES_FILTER_SHOWN, true);
        }
        self.filter_by(text, context);
    }

    /// Filters the files by `text`, which the box shows then.
    fn filter_by(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.layout.filter.text() == text {
            return;
        }
        self.layout.filter = ChangesFilter::new(text);
        if self.filter_field.read(context).text() != text {
            self.filter_field.update(context, |field, field_context| field.set_text(text, field_context));
        }
        self.arrange(context);
    }

    /// Reacts to what is done in the filter box: typing filters, the first Esc empties it, and the second hides it (GITCHANGES-082).
    fn follow_filter_field(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => {
                let text = self.filter_field.read(context).text().to_owned();
                self.filter_by(&text, context);
            }
            TextFieldEvent::Cancelled if !self.layout.filter.is_empty() => self.filter_by("", context),
            TextFieldEvent::Cancelled if self.is_filter_shown => self.toggle_filter(context),
            TextFieldEvent::Cancelled | TextFieldEvent::Submitted(_) => {}
        }
    }

    /// Sorts the list by the column that `name` names, or turns its order around when it is sorted by that already (GITCHANGES-081).
    ///
    /// # Errors
    ///
    /// Returns that there is no such column.
    pub(crate) fn sort_by(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.layout.sort_by(name)?;
        self.arrange(context);
        Ok(())
    }

    /// Opens the "..." menu of the files under its button, which is drawn at `button`, and ends it where that ends (COMPARE-078).
    pub(crate) fn open_menu(&mut self, button: &ToolbarButtonBounds, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(bounds) = button.get() else { return };
        let theme = ActiveTheme::of(context);
        let rows: Vec<MenuItem> = compared_files_menu();
        let left = (f32::from(bounds.right()) - menu_width(&rows, &theme, window, context)).max(0.0);
        let origin = point(px(left), bounds.bottom() + to_pixels(theme.metrics.git_changes_border));
        let popup = context.new(|popup_context| MenuPopup::new(rows, origin, window, popup_context));
        let closing = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, event_context| match event {
            MenuPopupEvent::Dismissed => {
                this.menu = None;
                event_context.notify();
            }
        });
        self.menu = Some((popup, closing));
        context.notify();
    }

    /// Returns the file at `path` among those that differ.
    fn file(&self, path: &RepositoryPath) -> Option<&CommitFile> {
        let files = &self.compared.as_ref()?.files;
        files.binary_search_by(|file| file.path.cmp(path)).ok().and_then(|index| files.get(index))
    }

    /// Reads both ends and their files in the background.
    fn read(&mut self, context: &mut Context<'_, Self>) {
        let origin = CommandDispatcher::origin(context);
        let (reader, guard, top_folder, names) = (Arc::clone(&self.reader), Arc::clone(&self.guard), self.top_folder.clone(), self.names.clone());
        let (layout, access) = (self.layout.clone(), FileAccess::now(context));
        self.looking = None;
        self.reading = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let folder = top_folder.clone();
            let may_read = task_context.background_spawn(async move { may_read(&guard, &folder) }).await;
            let compared = match may_read {
                Ok(()) => {
                    let running = reader.start_compared_read(&top_folder, names);
                    let read = running.result.recv().await;
                    drop(running);
                    read.unwrap_or_else(|_| Err("Git could not finish reading.".to_owned()))
                }
                Err(message) => Err(message),
            };
            let arranged = task_context
                .background_spawn(async move {
                    compared.map(|both| {
                        let arranged = ArrangedFiles::new(&both.files, layout);
                        let places = (!access.is_unrestricted()).then(|| Arc::new(FollowedPlaces::of(&top_folder, &both.files, &access)));
                        ArrangedComparison { compared: both, arranged, places }
                    })
                })
                .await;
            let taken = task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |origin_app| tab.update(origin_app, |this, update_context| this.take(arranged, update_context)))
            });
            tracing::trace!(is_there = taken.is_ok(), "two commits were read to compare them");
        }));
        self.tell(context);
    }

    /// Takes over both ends that were read with their files, and shows the file that was chosen before, or the topmost one. When they could not be read, what
    /// is shown stays (COMPARE-073).
    fn take(&mut self, read: Result<ArrangedComparison, String>, context: &mut Context<'_, Self>) {
        self.reading = None;
        let ArrangedComparison { compared, arranged, places } = match read {
            Ok(both) => both,
            Err(message) => {
                self.problem = Some(message.into());
                self.tell(context);
                return;
            }
        };
        self.reading_file = None;
        self.checking_file = None;
        self.choosing = None;
        self.arranging = None;
        self.ahead = None;
        self.moved.clear();
        self.followed = FollowedFiles::default();
        self.following = None;
        self.problem = None;
        self.compared = Some(Arc::new(compared));
        self.show_files(arranged, context);
        if self.arranged.layout != self.layout {
            // It has changed while both ends were read.
            self.arrange(context);
        }
        let (access, asker) = (FileAccess::now(context), CommandDispatcher::origin(context));
        if let Some(found) = places {
            self.followed.keep(asker, found);
        } else {
            self.following = Some(self.look(asker, access.clone(), None, context));
        }
        let is_open = |file: &&CommitFile| self.check(file, Asker { access: &access, places: self.known_places(context) }).is_ok();
        let first = self.chosen_file().filter(is_open).or_else(|| self.files_in_order().find(is_open)).cloned();
        if let Some(file) = first {
            self.show(&file, StepDirection::Next, context);
        } else {
            self.chosen = None;
            self.shown = ShownFile::Nothing;
        }
        // A branch can have moved while both were read, and nothing else would tell that.
        if let Some(git) = self.service.upgrade() {
            self.follow_repository(&git, context);
        }
        self.tell(context);
    }

    /// Returns the files in the order in which they are shown. Those in collapsed folders are left out.
    fn files_in_order(&self) -> impl Iterator<Item = &CommitFile> {
        self.arranged.rows.iter().filter_map(|row| self.file(row.path.as_ref()?))
    }

    /// Shows the files as `arranged`.
    fn show_files(&mut self, arranged: ArrangedFiles, context: &mut Context<'_, Self>) {
        let before = mem::replace(&mut self.arranged, Arc::new(arranged));
        let opened = Rc::clone(&self.opened);
        self.arranged.show_in(&self.tree, self.top_folder.clone(), self.chosen_row(), move |path| opened.borrow().contains(path), context);
        // The tree has let go of the rows of before, and thousands of them take a while to free.
        drop_in_background(before, context);
        self.tell(context);
    }

    /// Returns the row of the chosen file, unless its folder is collapsed or the filter leaves it out.
    fn chosen_row(&self) -> Option<usize> {
        self.arranged.row_of(self.chosen.as_ref()?)
    }

    /// Chooses `file`, gone to in `direction`, and shows its comparison once both versions are read. A read of another file that has not begun is given up.
    fn show(&mut self, file: &CommitFile, direction: StepDirection, context: &mut Context<'_, Self>) {
        self.chosen = Some(file.path.clone());
        let row = self.chosen_row();
        self.tree.update(context, |tree, tree_context| {
            tree.set_selected(row, tree_context);
            if let Some(index) = row {
                tree.scroll_to_row(index);
            }
        });
        self.reading_file = None;
        self.checking_file = None;
        self.choosing = None;
        let access = FileAccess::now(context);
        let ready =
            self.ahead.take_if(|ahead| ahead.path == file.path && ahead.versions.is_some() && access.is_unrestricted()).and_then(|ahead| ahead.versions);
        if let Some(versions) = ready {
            self.show_versions(versions, direction, context);
            return;
        }
        self.ahead = None;
        let origin = CommandDispatcher::origin(context);
        let reading = match self.wanted_versions(file, context) {
            Ok(wanted) => wanted.read(access, context),
            Err(message) => Task::ready(Err(message)),
        };
        self.reading_file = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let versions = reading.await;
            let shown = task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |origin_app| {
                    tab.update(origin_app, |this, update_context| {
                        this.reading_file = None;
                        this.show_versions(versions, direction, update_context);
                    })
                })
            });
            tracing::trace!(is_there = shown.is_ok(), "a file of two commits was read");
        }));
        self.tell(context);
    }

    /// Shows the chosen file, gone to in `direction`, of which `versions` was read, and reads the next one ahead.
    fn show_versions(&mut self, versions: ReadVersions, direction: StepDirection, context: &mut Context<'_, Self>) {
        let files = Rc::new(FilesOfTab(context.weak_entity()));
        let shown = match versions.and_then(|both| both.create_in_list(files, direction, context)) {
            Ok(comparison) => {
                comparison.update(context, |view, view_context| view.set_visibility(self.visibility, view_context));
                ShownFile::Comparison(comparison)
            }
            Err(sentence) => ShownFile::Sentence(sentence.into()),
        };
        if let ShownFile::Comparison(before) = mem::replace(&mut self.shown, shown) {
            // One that was never drawn cannot have the keyboard.
            self.replaced.get_or_insert(before);
        }
        if let Some(path) = &self.chosen {
            self.opened.borrow_mut().insert(path.clone());
        }
        self.tree.update(context, |_, tree_context| tree_context.notify());
        // What an agent goes through is read when it asks, with its own limits.
        if FileAccess::now(context).is_unrestricted() {
            self.read_ahead(context);
        }
        self.tell(context);
    }

    /// Reads the file below the chosen one, so that it is there when it is chosen next (COMPARE-075).
    fn read_ahead(&mut self, context: &Context<'_, Self>) {
        let below = self.chosen_row().and_then(|row| self.arranged.rows.iter().skip(row.saturating_add(1)).find_map(|next| next.path.clone()));
        let Some(file) = below.and_then(|path| self.file(&path)) else { return };
        let Ok(wanted) = self.wanted_versions(file, context) else { return };
        let path = file.path.clone();
        let reading = wanted.read(FileAccess::now(context), context);
        let read_path = path.clone();
        let keeping = context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let versions = reading.await;
            let kept = tab.update(task_context, |this, _| {
                if let Some(ahead) = this.ahead.as_mut().filter(|ahead| ahead.path == read_path) {
                    ahead.versions = Some(versions);
                }
            });
            tracing::trace!(is_there = kept.is_ok(), "the next file of two commits was read");
        });
        self.ahead = Some(ReadAhead { path, versions: None, _reading: keeping });
    }

    /// Returns what it takes to read both versions of `file`.
    ///
    /// # Errors
    ///
    /// Returns that this computer cannot have a file with its name.
    fn wanted_versions(&self, file: &CommitFile, app: &App) -> Result<WantedVersions, String> {
        let compared = self.compared.as_ref().ok_or_else(|| "Nothing is compared yet.".to_owned())?;
        let on_this_computer = |path: &RepositoryPath| absolute_os_path(&self.top_folder, path).ok_or_else(|| NO_SUCH_NAME.to_owned());
        Ok(WantedVersions {
            reader: Arc::clone(&self.reader),
            guard: Arc::clone(&self.guard),
            top_folder: self.top_folder.clone(),
            commits: [compared.left_commit().to_owned(), compared.compare.commit.id.clone()],
            paths: [on_this_computer(file.old_path.as_ref().unwrap_or(&file.path))?, on_this_computer(&file.path)?],
            file: file.clone(),
            detection: SystemEncoding::detection(app),
        })
    }

    /// Runs the command for what the pointer or a key did in the tree.
    fn follow_tree(&mut self, event: &TreeViewEvent, context: &mut Context<'_, Self>) {
        let row_at = |index: &usize| self.arranged.rows.get(*index);
        match event {
            TreeViewEvent::Selected(index) => {
                let Some(row) = row_at(index) else { return };
                if let Some(path) = &row.path {
                    if self.chosen.as_ref() != Some(path) {
                        run_later(CHOOSE_COMPARED_FILE, ("path", path.to_text()), context);
                    }
                } else {
                    // A folder is only a place on the way to the next file.
                    let selected = Some(*index);
                    self.tree.update(context, |tree, tree_context| tree.set_selected(selected, tree_context));
                }
            }
            TreeViewEvent::Toggled(index) => {
                if let Some(folder) = row_at(index).filter(|row| row.is_folder) {
                    run_later(TOGGLE_COMPARED_FOLDER, ("path", folder.tooltip.clone()), context);
                }
            }
            TreeViewEvent::Activated(index) => {
                if row_at(index).is_some_and(|row| row.path.is_some()) {
                    self.wants_text_focus = true;
                    context.notify();
                }
            }
            TreeViewEvent::HeadingClicked(column) => run_later(SORT_COMPARED_FILES, ("column", (*column).to_owned()), context),
            TreeViewEvent::ButtonPressed { .. }
            | TreeViewEvent::ContextMenuRequested { .. }
            | TreeViewEvent::CheckClicked(_)
            | TreeViewEvent::SelectionChanged { .. } => {}
        }
    }

    /// Looks in the background whether a compared branch is at another commit, once after each read of the repository, whose state can be the same although a
    /// branch has moved (COMPARE-077).
    fn follow_repository(&mut self, service: &Entity<GitService>, context: &mut Context<'_, Self>) {
        let git = service.read(context);
        let number = git.refs_epoch();
        if self.looking.as_ref().is_some_and(|(known, _)| *known == number) || self.reading.is_some() || !self.is_of_branches() {
            return;
        }
        if git.state().snapshot().is_none_or(|snapshot| snapshot.top_folder != self.top_folder) {
            return;
        }
        let Some(compared) = self.compared.clone() else { return };
        let (reader, guard, top_folder) = (Arc::clone(&self.reader), Arc::clone(&self.guard), self.top_folder.clone());
        let reading = context.background_spawn(async move {
            may_read(&guard, &top_folder)?;
            let refs = reader.read_refs(&top_folder)?;
            let has_moved = |end: &&crate::ComparedEnd| {
                let branch = refs.branches.iter().find(|branch| Some(branch.ref_name()) == end.reference);
                branch.is_some_and(|known| known.commit != end.commit.id)
            };
            Ok::<_, String>([&compared.base, &compared.compare].into_iter().filter(has_moved).map(crate::ComparedEnd::title).collect::<Vec<_>>())
        });
        let looking = context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let moved = match reading.await {
                Ok(moved) => moved,
                Err(message) => {
                    tracing::warn!(message, "it is not known whether a compared branch has moved");
                    return;
                }
            };
            let told = tab.update(task_context, |this, update_context| {
                if this.moved != moved {
                    this.moved = moved;
                    this.tell(update_context);
                }
            });
            tracing::trace!(is_there = told.is_ok(), "the compared branches were looked up");
        });
        self.looking = Some((number, looking));
    }

    /// Notes that what the state tells has changed.
    fn tell(&mut self, context: &mut Context<'_, Self>) {
        self.state_number = self.state_number.saturating_add(1);
        context.notify();
    }

    /// Returns the comparison that is shown.
    fn comparison(&self) -> Option<&Entity<ComparisonDocument>> {
        if let ShownFile::Comparison(comparison) = &self.shown { Some(comparison) } else { None }
    }

    /// Gives the comparison the keyboard when Enter was pressed in the tree or the one before had it (COMPARE-041), as soon as the chosen file is shown.
    pub(crate) fn hand_focus_on(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.replaced.take().is_some_and(|before| before.focus_handle(context).contains_focused(window, context)) {
            self.wants_text_focus = true;
        }
        if !self.wants_text_focus || self.reading_file.is_some() {
            return;
        }
        self.wants_text_focus = false;
        if let Some(handle) = self.comparison().map(|comparison| comparison.focus_handle(context)) {
            window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
        }
    }

    /// Gives the filter box the keyboard when it was shown for that, and the tree when the box went away with it.
    pub(crate) fn hand_filter_focus_on(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let field = self.filter_field.read(context).focus_handle(context);
        let target = if mem::take(&mut self.wants_filter_focus) {
            field
        } else if !self.is_filter_shown && field.is_focused(window) {
            self.focus_handle.clone()
        } else {
            return;
        };
        window.defer(context, move |deferred_window, app| deferred_window.focus(&target, app));
    }

    /// Returns the Git feature, unless it has ended.
    pub(crate) fn git(&self) -> Option<Entity<GitService>> {
        self.service.upgrade()
    }
}

impl fmt::Debug for ComparedCommitsTab {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ComparedCommitsTab").field("names", &self.names).finish_non_exhaustive()
    }
}

impl DocumentView for ComparedCommitsTab {
    fn title(&self) -> SharedString {
        let read = self.compared.as_ref().map(|compared| [compared.base.title(), compared.compare.title()]);
        self.names.title(&read.unwrap_or_else(|| self.names.shown())).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        "compare"
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> serde_json::Value {
        serde_json::json!({ "kind": "compared-commits", "isReading": self.is_reading() })
    }

    fn words(&self, _: &App) -> Option<TabWords> {
        Some(words_of_compared_commits(&self.top_folder, &self.names))
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        self.comparison().map(|comparison| comparison.clone().into())
    }

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        self.comparison().map_or_else(|| Ok(Vec::new()), |comparison| comparison.read(app).text_parts(app))
    }

    fn second_view(&self, app: &App) -> Option<SecondView> {
        self.comparison()?.read(app).second_view(app)
    }

    fn shown_document(&self, app: &App) -> Option<DocumentEntry> {
        self.comparison()?.read(app).shown_document(app)
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.visibility = visibility;
        if let Some(comparison) = self.comparison().cloned() {
            comparison.update(context, |view, view_context| view.set_visibility(visibility, view_context));
        }
    }
}

impl Focusable for ComparedCommitsTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ComparedFileList for FilesOfTab {
    fn has_file(&self, direction: StepDirection, app: &App) -> bool {
        self.0.upgrade().is_some_and(|tab| tab.read(app).neighbor(direction, app).is_some())
    }

    fn open_file(&self, direction: StepDirection, app: &mut App) -> Result<Option<StepUnderWay>, String> {
        let tab = self.0.upgrade().ok_or_else(|| "The tab is closed.".to_owned())?;
        tab.update(app, |shown, context| shown.go_on(direction, context))
    }
}

impl WantedVersions {
    /// Reads both versions in the background, at the same time, once it is known that whoever `access` belongs to may use both paths (COMPARE-104).
    fn read(self, access: FileAccess, context: &Context<'_, ComparedCommitsTab>) -> Task<ReadVersions> {
        let wanted = Arc::new(self);
        let (checked, executor) = (Arc::clone(&wanted), context.background_executor().clone());
        context.background_spawn(async move {
            checked.paths.iter().try_for_each(|path| access.check_on_disk(path))?;
            may_read(&checked.guard, &checked.top_folder)?;
            let left = executor.spawn(async move { wanted.version(ComparedSide::Left) });
            let right = checked.version(ComparedSide::Right);
            Ok(ComparisonOfVersions { left: left.await, right })
        })
    }

    /// Reads the version on `side`, or tells why it has no text (COMPARE-062 to COMPARE-064).
    fn version(&self, side: ComparedSide) -> ComparedVersion {
        let ([left, right], [left_path, right_path]) = (&self.commits, &self.paths);
        let old_place = self.file.old_path.as_ref().unwrap_or(&self.file.path);
        let (this, other, path, missing_kind) = match side {
            ComparedSide::Left => ((left, old_place), (right, &self.file.path), left_path, ChangeKind::Added),
            ComparedSide::Right => ((right, &self.file.path), (left, old_place), right_path, ChangeKind::Deleted),
        };
        if self.file.kind == missing_kind {
            return ComparedVersion { path: path.clone(), version: VersionName::from(MISSING_VERSION), text: EarlierText::Missing };
        }
        let reading = CommittedReading {
            reader: Arc::clone(&self.reader),
            guard: Arc::clone(&self.guard),
            top_folder: self.top_folder.clone(),
            commit: this.0.clone(),
            place: this.1.clone(),
            detection: self.detection,
            compared_with: Some((other.0.clone(), other.1.clone())),
        };
        ComparedVersion { path: path.clone(), version: VersionName::from(short_id(this.0)), text: reading.read_or_tell() }
    }
}

/// Returns the tree of files, which has the keyboard with `focus`. It looks as those of the Git Changes window do.
fn new_tree(focus: FocusHandle, context: &mut Context<'_, ComparedCommitsTab>) -> Entity<TreeView> {
    context.new(|tree_context| {
        let theme = ActiveTheme::of(tree_context);
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        TreeView::new()
            .with_name("git-compared-files")
            .with_focus_handle(focus)
            .without_status_slot()
            .with_row_geometry(metrics.git_changes_tree_row_height, metrics.git_changes_tree_indent)
            .with_row_colors(colors.git_tree_file_text, colors.git_tree_dim_text, colors.git_tree_row_hover_fill)
            .with_columns(list_columns(metrics))
    })
}

/// Returns what is said of the file at `path`, which does not differ.
fn not_among_files(path: &RepositoryPath) -> String {
    format!("{} is not one of the files that differ.", path.to_shown_text())
}

/// Runs `command` with the argument `name`, which is `value`, once the event at hand is over.
fn run_later(command: CommandId, (name, value): (&'static str, String), context: &mut Context<'_, ComparedCommitsTab>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &CommandArguments::default().with(name, value), app);
        tracing::debug!(%command, ?outcome, "a command of two compared commits");
    });
}
