//! The [`GitService`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, BackgroundExecutor, Context, Entity, Image, SharedString, Subscription, Task, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind, PermissionNeed};
use rustide_platform::{FolderDepth, FolderWatch, FolderWatchEvents};
use rustide_user_interface::{
    AgentPermissions, BackgroundDrop, CHANGE_CLOSED_FILES, ClosedFolder, ClosedFolders, CommandAgentNeeds, CommandDispatcher, CommandHandler, CommandRunCheck,
    ConventionFileChanges, DocumentEntry, DocumentWell, Evaluations, ExitWork, FileAccess, GIT_FOLDER_REFUSAL, LanguageHost, MaybeStartingCommandHandler,
    OutputService, Question, QuestionId, QuestionService, RUN_PROGRAMS, RecentSolutions, RenamedFiles, SaveProblem, SavePurpose, SavedDocuments, Setting,
    SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage, ToolbarButtonBounds, agent_refusal, drop_in_background, follow_changed_files,
    refresh_main_window_overlays, register_exit_work, save_documents,
};
use rustide_workspace::{AgentWriting, OutputEntry, OutputText};
use serde_json::{Value, json};

use crate::{
    ALLOW_FORCE_PUSH, ASK_BEFORE_USING_UNSAVED_FILES, AcceptedMerge, BranchReference, COMMIT_ALL_INCLUDES_NEW_FILES, ChangeKind, ChangeSection, CommitFile,
    CommitScope, DOWNLOAD_AUTHOR_IMAGES, FailureReason, GitOperation, GitServiceOptions, IndexPart, OngoingOperationKind, OperationOutcome, OperationProgress,
    OperationReport, OperationRunner, RepositoryPath, RepositoryReader, RepositoryReading, RepositorySnapshot, ResetMode, RunningRead, SHOW_TOOLBAR_FETCH,
    SHOW_TOOLBAR_PULL, SHOW_TOOLBAR_PUSH, SHOW_TOOLBAR_SYNC, Stash, StashKind, StashReapply, SwitchKind,
    agent_operations::{AgentClaim, AgentLookUp},
    annotate_commands::{OpenAnnotations, register_annotate},
    author_image_downloader::AuthorImageDownloader,
    author_picture_url::{PictureAddress, normalized_email},
    author_pictures::{AuthorPictureCommit, AuthorPictures, picture_from_bytes},
    bar_message::{BarAction, BarMessage},
    branch_commands::{DeletedBranch, register_branch_commands},
    branch_dialog_form::BranchDialogForm,
    branch_picker::{BranchPicker, register_overlay as register_branch_picker_overlay},
    branch_picker_state::BranchPickerState,
    branch_question::{CANCEL_ANSWER as BRANCH_CANCEL_ANSWER, DELETE_ANSWER, DeleteFacts, LeavingCommitsFacts, NoBranchCount, delete_question},
    branches_data::BranchesData,
    change_marks,
    changed_file_telling::{ChangedFileTelling, ToldFiles},
    changes_commands::{MANAGE_REMOTES, OPEN_IN_BROWSER, STAGE_RENAME, TOGGLE_AMEND},
    changes_questions::{
        AMEND_ANSWER, AmendFacts, CANCEL_ANSWER, STAGE_ANYWAY_ANSWER, StageMarkersFacts, UNDO_ANSWER, UndoFacts, amend_question, register_change_questions,
        stage_markers_question, undo_question,
    },
    changes_selection::{SelectedPath, SelectedRows},
    commit_details_files::register_commit_files,
    commit_files_state::{CommitFilesState, sorted_by_path, unreadable_files},
    commit_messages::{CommitMessages, committed_text},
    compare_commands::{OpenComparison, register_compare_with_unmodified},
    compare_conflict::register_compare_conflict,
    compared_commits_commands::register_compared_commits,
    compared_commits_state::register_compared_commits_state,
    conflict_bars::register_conflict_bars,
    difference_commands::register_undo_difference,
    git_commands::{CANCEL_OPERATION, CLOSE_MESSAGE, COMMIT_ENTRY, COMMIT_FILES, NEEDS_COMMIT, REFRESH, RESTORE_DELETED_BRANCH, SET_COMMIT_MESSAGE},
    git_menu::register_git_menu,
    git_settings::{COMMIT_CHANGES_AFTER_MERGE, register_git_settings},
    git_status_bar::register_git_status_bar,
    github_commit::{GithubRepository, avatar_url_from_commit, candidate_commit_ids, github_commit_url, github_repository},
    history_commands::UNDO_BRANCH_CHANGE,
    history_questions::{
        KnownHistory, ResetFacts, SquashFacts, checkout_commit_question, cherry_pick_question, delete_tag_question, is_commit_id_or_prefix,
        looks_like_commit_id, register_history_questions, reset_question, revert_commit_question, squash_question,
    },
    history_window::GitRepositoryWindow,
    identity::{IdentityState, register_identity_commands},
    identity_form::PendingCommit,
    index_comparison::FollowedComparison,
    known_repository::{KnownRepository, is_same_repository, scan_known_repositories},
    merge_commands::{NO_MERGE_EDITOR, OTHER_REPOSITORY, active_merge_tab, register_merge_commands},
    merge_editor_tab::MergeQuestion,
    merge_questions::{ACCEPT_ANSWER, AcceptMergeFacts, accept_merge_question, register_merge_questions},
    merge_state::register_merge_state,
    named_places::NamedPlaces,
    operation_command::{OperationCommand, OperationContext, OperationProblem, delete_branch_agent_needs, find_stash, is_newest_commit},
    operation_kind::OperationKind,
    operation_list::{BranchOutcome, OperationList, RequestedOperation, StartedOperation},
    peek_difference::register_peek_difference,
    permalink::register_copy_permalink,
    previous_version::register_compare_with_previous,
    program_starter::ProgramStarter,
    range_commands::register_range_commands,
    reading_guard::{LookedUp, ReadingGuard},
    remotes_dialog::{RemotesState, register_remotes_commands},
    repository_picker::register_repository_picker,
    repository_state::RepositoryState,
    returning_tabs::register_tabs_that_return,
    saving_before_operation::{CANCEL, SAVE, WantedOperation, paths_of, register_saving_questions},
    server_questions::{
        ABORT_ANSWER, AbortFacts, DELETE_REMOTE_BRANCH_ANSWER, DeleteRemoteBranchFacts, FORCE_PUSH_ANSWER, ForcePushFacts, PULL_ANSWER, PULL_THEN_PUSH_ANSWER,
        REMOVE_REMOTE_ANSWER, REPLACE_ANSWER, RemoveRemoteFacts, ReplaceFileFacts, abort_question, delete_remote_branch_question, force_push_question,
        push_failed_question, register_server_questions, remove_remote_question, replace_file_question,
    },
    solution_explorer as solution_explorer_provider,
    stash::{files_word, stashed_file_count},
    stash_questions::{
        BranchQuestionFacts, DROP_ALL_ANSWER, DROP_ANSWER, DropAllFacts, DropFacts, MERGE_ANSWER, REBASE_ANSWER, STASH_AND_LEAVE_ANSWER,
        STASH_AND_REAPPLY_ANSWER, SwitchFacts, drop_all_question, drop_question, merge_question, rebase_question, register_stash_questions, switch_question,
    },
    untold_operations::UntoldOperations,
    work_tree_before::WorkTreeBefore,
};

/// The command that ticks or unticks a button beside the branch box (GITREMOTE-002).
pub(crate) const TOGGLE_TOOLBAR_ACTION: CommandId = CommandId::new("git.toggle-toolbar-action");

/// The argument of [`TOGGLE_TOOLBAR_ACTION`]: `fetch`, `pull`, `push` or `sync`.
const TOOLBAR_ACTION: &[CommandParameter] =
    &[CommandParameter { name: "action", description: "The button: fetch, pull, push or sync.", kind: ParameterKind::Text, is_required: true }];

/// How long nothing has to change before the repository is read again (GITBASE-013).
const PAUSE: Duration = Duration::from_millis(500);

/// How long changes that keep coming can put off reading.
const LONGEST_PAUSE: Duration = Duration::from_secs(2);

/// How long an operation runs before the status bar names it (GITBASE-031).
const SHORT_OPERATION: Duration = Duration::from_millis(500);

/// How long an operation may go on after its solution was closed, before it is cancelled if it can be (GITBASE-033).
const CLOSING_PATIENCE: Duration = Duration::from_secs(5);

/// How long Rustide waits for operations when it exits (GITBASE-095).
const EXIT_PATIENCE: Duration = Duration::from_secs(10);

/// How long changes of the commit message are collected before they are written.
const WRITE_DELAY: Duration = Duration::from_millis(500);

/// How long a read runs before the Git Changes window shows its progress line (GITBASE-022).
const READ_PROGRESS_DELAY: Duration = Duration::from_secs(1);

/// How long an operation runs before the message bar names it and offers Cancel (GITBASE-032).
const BAR_NAMING_DELAY: Duration = Duration::from_secs(2);

/// Why an operation that waited for its turn or for an answer is dropped when its solution or repository is no longer shown (GITBASE-015).
pub(crate) const STALE_OPERATION_PROBLEM: &str = "Nothing was done, because another solution or repository was opened meanwhile.";

/// What a person reads when Rustide does not read the repository by itself (GITBASE-103).
const WAITING_MESSAGE: &str = "Rustide has not read the Git repository again, because an AI agent changed files and Git would run a program that lies among \
     them. Refresh to go on.";

/// What a person reads who wants an operation for which there was nothing to do when Rustide read last, before it began to wait.
const READING_FIRST: &str = "Rustide reads the Git repository again first, because what it knew was old. Try this again after that.";

/// The name of the output that holds everything Git, the user's hooks and the servers wrote (GITBASE-035).
pub(crate) const OUTPUT_NAME: &str = "Git";

/// What replaces the text of the message box.
const MESSAGE_TEXT: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "The whole text of the message box.", kind: ParameterKind::Text, is_required: true }];

/// The commit or stash whose files `git.commit-files` reads (GITHISTORY-091, GITSTASH-030).
const COMMIT_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "commit", description: "The id of the commit or stash whose files are read.", kind: ParameterKind::Text, is_required: true }];

/// Who wants the next read of the repository.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum NextRead {
    /// Rustide itself or an agent, so the read may have to wait for a person (GITBASE-103).
    #[default]
    OfRustide,
    /// A person, for whom nothing waits.
    OfPerson,
}

/// The one reader of the open solution's repository for the whole of Rustide, and the one place that changes it (GITBASE-010, GITBASE-030). Everything that
/// shows something about the repository observes it.
///
/// It reads when a solution is opened, when it is told to, and after changes on disk, after saving a document and when Rustide's window becomes active, but
/// never two times at once and not too often (GITBASE-013). Reading, comparing and counting happen away from the user interface thread, which only takes over
/// the finished state. The folders with the repository's own data are closed to AI agents as soon as they were read (GITBASE-098).
///
/// Operations run one after the other, away from the user interface thread as well. The repository is read again after each, and only then it counts as ended
/// (GITBASE-083). Rustide waits for [`GitService::finish_operations`] when it exits.
#[derive(Debug)]
pub struct GitService {
    /// What reads the repository.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// The folder of the open solution.
    pub(crate) folder: Option<PathBuf>,
    /// What is known about the repository.
    pub(crate) state: Arc<RepositoryState>,
    /// The top folder of the repository that was shown last, also while a read finds none (GITBASE-104).
    shown_top_folder: Option<PathBuf>,
    /// The number of the state, which grows when the state changes (GITBASE-094).
    state_number: u64,
    /// Grows when an operation succeeded or a read ended, whose result may have changed the branches or tags (GITHISTORY-011, GITHISTORY-090).
    refs_epoch: u64,
    /// The read that runs. Dropping it ends the read.
    read: Option<Task<()>>,
    /// Whether the user asked for another read while one was running.
    is_refresh_wanted: bool,
    /// What tells whether Rustide may read by itself (GITBASE-103).
    guard: Arc<ReadingGuard>,
    /// Whether Rustide has not read when it wanted to, because it waits for a person.
    waits_for_person: bool,
    /// Who wants the next read.
    next_read: NextRead,
    /// The changes since the last read was started.
    changes: Option<Changes>,
    /// The wait until the changes are read.
    pause: Option<Task<()>>,
    /// The end of the last read and how long it took.
    last_read: Option<(Instant, Duration)>,
    /// The paths of the open documents with unsaved changes.
    unsaved_documents: Vec<PathBuf>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// What changes the repository. Without it, Rustide only reads.
    pub(crate) operation_runner: Option<Arc<dyn OperationRunner>>,
    /// The operations.
    operations: OperationList,
    /// The operations whose changed files the language host has not heard of yet (DIAG-016).
    untold_operations: UntoldOperations,
    /// How many operations start once the documents are saved that the user wanted to save for them.
    prepared_count: usize,
    /// Closes when the look-up that began last is over and what came after it was done, so that the next one goes on in its order (GITBASE-085).
    last_look_up: Option<Receiver<()>>,
    /// The question that the service asked last, so that it can be taken back when another solution is opened.
    pub(crate) question: Option<QuestionId>,
    /// Follows the operation that runs. Dropping it does not end the operation.
    operation_task: Option<Task<()>>,
    /// Names the operation that runs in the status bar when it takes long.
    naming: Option<Task<()>>,
    /// The text that the status bar had before an operation was named there, and the one that names it.
    status_texts: Option<NamedStatusText>,
    /// Cancels the operation that runs when its solution was closed and it takes too long.
    closing: Option<Task<()>>,
    /// Those that wait until no operation runs or waits. Each channel closes then.
    idle_waiters: Vec<Sender<()>>,
    /// The dialog for the name and e-mail address of commits and the commit that waits for it (GITBASE-043).
    pub(crate) identity: IdentityState,
    /// What the message bar says.
    bar_message: Option<BarMessage>,
    /// The content of the files in conflict when they were first seen, to tell when one was edited since the conflict arose (GITCONFLICT-022).
    conflict_baseline: BTreeMap<RepositoryPath, Option<u64>>,
    /// The comparisons with the last commit that were opened, which follow it (COMPARE-051).
    pub(crate) open_comparisons: Vec<OpenComparison>,
    /// The tabs that show who changed the lines of a file (GITLINK-041).
    pub(crate) open_annotations: OpenAnnotations,
    /// The open comparisons in which a version from the index has part, which are looked at after each reading (COMPARE-051).
    pub(crate) followed_comparisons: Vec<FollowedComparison>,
    /// The numbers of stage operations whose conflict markers the user confirmed to stage anyway (GITCONFLICT-021).
    confirmed_marker_stages: BTreeSet<u64>,
    /// The remote and branch that a push-like operation that runs will push to, for the question after a refused push (GITREMOTE-042).
    running_push_target: Option<PushTarget>,
    /// The merge that the running operation accepts, whose editor waits for the end (MERGEEDITOR-060).
    running_merge: Option<Arc<AcceptedMerge>>,
    /// The dialog for the repository's remotes (GITREMOTE-060).
    pub(crate) remotes: RemotesState,
    /// The text of the message box, for each repository.
    messages: CommitMessages,
    /// The rows that the Git Changes window has selected in the sections that staging and unstaging act on (GITCHANGES-090).
    selected_rows: SelectedRows,
    /// How far a long read and a long operation have got in showing that they take long.
    progress: ServiceProgress,
    /// Sets [`ServiceProgress::read_is_long`] after [`READ_PROGRESS_DELAY`].
    read_progress: Option<Task<()>>,
    /// Names the operation that runs in the message bar after [`BAR_NAMING_DELAY`].
    bar_naming: Option<Task<()>>,
    /// Where everything Git wrote goes, for the Details link of the message bar (GITBASE-035).
    output: Option<OutputText>,
    /// Takes over a message that was kept from an earlier run.
    loading: Option<Task<()>>,
    /// Writes the messages that have changed, from the first change until everything is written.
    writing: Option<Task<()>>,
    /// Takes the folders that have to be followed, each time all of them.
    followed_folders: Sender<Vec<PathBuf>>,
    /// Waits for changes in the followed folders.
    _following: Task<()>,
    /// The subscriptions to the solution and the documents, and to the end of Rustide.
    _subscriptions: Vec<Subscription>,
    /// Starts the file manager and terminals for the repository's folder (GITREMOTE-022).
    program_starter: Arc<dyn ProgramStarter>,
    /// Whether the Amend check box is ticked, and the message that ticking it put into the message box (GITCHANGES-070, GITCHANGES-071).
    amend: AmendState,
    /// The files on disk that the operation that runs changes, so that open documents follow them when it succeeded (GITBASE-052).
    running_changed_paths: Vec<PathBuf>,
    /// The text of the filter box of the sections, which Stage All and Unstage All then act on (GITCHANGES-060).
    filter_text: String,
    /// The rename that was made in Rustide and whose two names the message bar offers to stage (GITCHANGES-066).
    pending_rename: Option<PendingRename>,
    /// Goes up with each rename that is reported, so that a read that began before it does not judge the offer from a state that cannot know it.
    rename_epoch: u64,
    /// The repository the user chose to see instead of the solution's, while it is another one (GITBAR-013).
    chosen_repository: Option<PathBuf>,
    /// The top folder of the open solution's own repository, found in the background (GITBAR-013).
    solution_repository: Option<PathBuf>,
    /// The repositories Rustide knows about, in the order the repository picker lists them (GITBAR-013).
    known_repositories: Vec<KnownRepository>,
    /// The task that looks for the repositories Rustide knows about, while one runs.
    repository_scan: Option<Task<()>>,
    /// Whether the repository picker is open (GITBAR-013).
    is_repository_picker_open: bool,
    /// The commit of the stash row that the Git Changes window has selected (GITSTASH-030).
    selected_stash: Option<String>,
    /// The stash that was dropped last, which `git.restore-dropped-stash` puts back (GITSTASH-024).
    dropped_stash: Option<DroppedStash>,
    /// The stash that the drop that runs will remove, until its outcome is known (GITSTASH-024).
    pending_drop: Option<DroppedStash>,
    /// The branch switch that the operation that runs does (GITBRANCH-022, GITBRANCH-063).
    pending_switch: Option<PendingSwitch>,
    /// The branch switch whose refusal for uncommitted changes waits for the state read that follows (GITBRANCH-022).
    refused_switch: Option<PendingSwitch>,
    /// The stash whose details the tool window shows (GITSTASH-026).
    viewed_stash: Option<ViewedStash>,
    /// The files of the commit or stash that `git.commit-files` read (GITHISTORY-091).
    commit_files: CommitFilesState,
    /// Goes up with each read of the files of a commit, so that a late answer is dropped.
    commit_files_generation: u64,
    /// The read of the branches that runs. Dropping it ends the read (GITBRANCH-072).
    pub(crate) branch_read: Option<Task<()>>,
    /// The branches as they were last read, and how far reading them is (GITBRANCH-071, GITBRANCH-072).
    pub(crate) branches: BranchesData,
    /// Whether and where the branch picker is open, its tab and its filter (GITBRANCH-001, GITBRANCH-071).
    pub(crate) picker: BranchPickerState,
    /// The branch dialog that is open, if any (GITBRANCH-040, GITBRANCH-071).
    pub(crate) branch_dialog: Option<BranchDialogForm>,
    /// The branch that was deleted last and that Undo makes again until the next operation (GITBRANCH-054).
    pub(crate) pending_deleted_branch: Option<DeletedBranch>,
    /// The view of the branch picker, which the main window draws while the picker is open (GITBRANCH-001).
    pub(crate) branch_picker_view: Option<Entity<BranchPicker>>,
    /// The last bounds of the branch box of the Git Changes window, under which the picker opens (GITBRANCH-001).
    pub(crate) branch_box_bounds: ToolbarButtonBounds,
    /// How many commits a reset would take off the branch, read in the background for the question before it (GITHISTORY-061).
    reset_count: Option<ResetCount>,
    /// The commits on no branch at the commit that is checked out, with the repository and commit they were counted at (GITBRANCH-033).
    pub(crate) no_branch_count: Option<NoBranchCount>,
    /// What the Git Repository window last told the service it has read of the references and history (GITHISTORY-061, GITHISTORY-062).
    known_history: Option<KnownHistory>,
    /// The branch change that the message bar last offered Undo for, until the next operation (GITHISTORY-063).
    pending_undo: Option<PendingUndo>,
    /// The Git Repository window, while it is registered, whose branch filter the command `git.set-branch-filter` also sets (GITHISTORY-016).
    pub(crate) git_repository_window: Option<WeakEntity<GitRepositoryWindow>>,
    /// The pictures of commit authors that were downloaded (GITHISTORY-035).
    author_pictures: AuthorPictures,
    /// What downloads the pictures of commit authors. Without one, authors show circles with their initials.
    author_image_downloader: Option<Arc<dyn AuthorImageDownloader>>,
}

/// What the read of the repository counted of the commits on no branch (GITBRANCH-033).
#[derive(Debug, Clone, PartialEq, Eq)]
struct CountedNoBranch {
    /// Whether the read ended with a reading; when it did not, what was counted before stays.
    has_reading: bool,
    /// The count, when a commit is checked out instead of a branch.
    count: Option<NoBranchCount>,
}

/// How many commits a reset to a commit would take off the branch (GITHISTORY-061).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ResetCount {
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The branch's head when the count was read.
    head: String,
    /// The commit that the branch would move to.
    commit: String,
    /// The number of commits the branch has that the commit does not.
    count: u64,
}

/// A branch change that the message bar offers Undo for, with what it must still find when Undo runs (GITHISTORY-063, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingUndo {
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The branch that was changed.
    branch: Option<String>,
    /// The branch's head after the change.
    head: String,
    /// The commit that the branch was at before the change, which Undo moves it back to.
    commit: String,
}

/// What a new [`GitService`] works with, before it is put into its entity.
struct ServiceSetup {
    /// What reads the repository.
    reader: Arc<dyn RepositoryReader>,
    /// What changes the repository. Without it, Rustide only reads.
    operation_runner: Option<Arc<dyn OperationRunner>>,
    /// The folder that keeps unfinished commit messages from one run to the next.
    message_folder: Option<PathBuf>,
    /// What follows the repository's folders.
    folder_watch: Option<(FolderWatch, FolderWatchEvents)>,
    /// Starts the file manager and terminals for the repository's folder.
    program_starter: Arc<dyn ProgramStarter>,
    /// Where everything Git wrote goes, for the Details link of the message bar.
    output: Option<OutputText>,
    /// What downloads the pictures of commit authors (GITHISTORY-035).
    author_image_downloader: Option<Arc<dyn AuthorImageDownloader>>,
}

/// Whether the Amend check box is ticked, and what ticking it put into the message box (GITCHANGES-070, GITCHANGES-071).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct AmendState {
    /// Whether it is ticked.
    is_checked: bool,
    /// The message that ticking it put into an empty message box, which unticking takes away again while it is unchanged.
    auto_message: Option<String>,
}

/// A rename made in Rustide, with the absolute old and new path (GITCHANGES-066).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingRename {
    /// Where the file was.
    old: PathBuf,
    /// Where it is now.
    new: PathBuf,
    /// The epoch of the report, which a read must have begun after to judge the offer.
    epoch: u64,
}

/// What a question before an operation asks about, which is checked again when it is answered (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfirmationFacts {
    /// The files of an undo.
    Undo(UndoFacts),
    /// The last commit of an amend that is on the server.
    Amend(AmendFacts),
    /// The commit that is checked out without a branch (GITBRANCH-033).
    CheckoutCommit {
        /// The commit.
        commit: String,
    },
    /// The commit that is reverted (GITHISTORY-060).
    RevertCommit {
        /// The commit.
        commit: String,
    },
    /// The branch that is reset (GITHISTORY-061).
    Reset(ResetFacts),
    /// The commit that is cherry-picked (GITHISTORY-060).
    CherryPickCommit {
        /// The commit.
        commit: String,
    },
    /// The commits that are squashed (GITHISTORY-062).
    Squash(SquashFacts),
    /// The tag that is deleted (GITHISTORY-064).
    DeleteTag {
        /// The tag.
        tag: String,
    },
    /// The message of the newest commit, which is on the server, that is amended (GITHISTORY-051).
    AmendMessage {
        /// The commit.
        commit: String,
        /// The new message.
        message: String,
    },
    /// The branch of a deletion and the commits only it has (GITBRANCH-052, GITBASE-063).
    Delete(DeleteFacts),
    /// The stash of a drop.
    Drop(DropFacts),
    /// The stashes of a drop of all of them.
    DropAll(DropAllFacts),
    /// The branches of a merge.
    Merge(BranchQuestionFacts),
    /// The branches of a rebase.
    Rebase(BranchQuestionFacts),
    /// The branch on the server that a force push replaces (GITREMOTE-044).
    ForcePush(ForcePushFacts),
    /// The operation in progress that is aborted (GITCONFLICT-030).
    Abort(AbortFacts),
    /// The conflicted file that a side's version replaces (GITCONFLICT-022).
    ReplaceFile(ReplaceFileFacts),
    /// The remote that is removed (GITREMOTE-060).
    RemoveRemote(RemoveRemoteFacts),
    /// The branch on the server that is deleted (GITBRANCH-053).
    DeleteRemoteBranch(DeleteRemoteBranchFacts),
    /// The files in conflict that still hold conflict markers and are staged anyway (GITCONFLICT-021).
    StageMarkers(StageMarkersFacts),
    /// The file whose merge is accepted with open conflicts (MERGEEDITOR-061).
    AcceptMerge(AcceptMergeFacts),
}

impl ConfirmationFacts {
    /// Returns whether both are of the same kind of question.
    const fn is_same_kind(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Undo(_), Self::Undo(_))
                | (Self::Amend(_) | Self::AmendMessage { .. }, Self::Amend(_) | Self::AmendMessage { .. })
                | (Self::CheckoutCommit { .. }, Self::CheckoutCommit { .. })
                | (Self::RevertCommit { .. }, Self::RevertCommit { .. })
                | (Self::Reset(_), Self::Reset(_))
                | (Self::CherryPickCommit { .. }, Self::CherryPickCommit { .. })
                | (Self::Squash(_), Self::Squash(_))
                | (Self::DeleteTag { .. }, Self::DeleteTag { .. })
                | (Self::Delete(_), Self::Delete(_))
                | (Self::Drop(_), Self::Drop(_))
                | (Self::DropAll(_), Self::DropAll(_))
                | (Self::Merge(_), Self::Merge(_))
                | (Self::Rebase(_), Self::Rebase(_))
                | (Self::ForcePush(_), Self::ForcePush(_))
                | (Self::Abort(_), Self::Abort(_))
                | (Self::ReplaceFile(_), Self::ReplaceFile(_))
                | (Self::RemoveRemote(_), Self::RemoveRemote(_))
                | (Self::DeleteRemoteBranch(_), Self::DeleteRemoteBranch(_))
                | (Self::StageMarkers(_), Self::StageMarkers(_))
                | (Self::AcceptMerge(_), Self::AcceptMerge(_))
        )
    }

    /// Returns the answer that carries the question out.
    const fn action_answer(&self) -> &'static str {
        match self {
            Self::Undo(_) => UNDO_ANSWER,
            Self::Amend(_) | Self::AmendMessage { .. } => AMEND_ANSWER,
            Self::CheckoutCommit { .. } => "checkout",
            Self::RevertCommit { .. } => "revert",
            Self::Reset(_) => "reset",
            Self::CherryPickCommit { .. } => "cherry-pick",
            Self::Squash(_) => "squash",
            Self::DeleteTag { .. } => "delete",
            Self::Delete(_) => DELETE_ANSWER,
            Self::Drop(_) => DROP_ANSWER,
            Self::DropAll(_) => DROP_ALL_ANSWER,
            Self::Merge(_) => MERGE_ANSWER,
            Self::Rebase(_) => REBASE_ANSWER,
            Self::ForcePush(_) => FORCE_PUSH_ANSWER,
            Self::Abort(_) => ABORT_ANSWER,
            Self::ReplaceFile(_) => REPLACE_ANSWER,
            Self::RemoveRemote(_) => REMOVE_REMOTE_ANSWER,
            Self::DeleteRemoteBranch(_) => DELETE_REMOTE_BRANCH_ANSWER,
            Self::StageMarkers(_) => STAGE_ANYWAY_ANSWER,
            Self::AcceptMerge(_) => ACCEPT_ANSWER,
        }
    }
}

/// An agent's command or answer that waits until it is known where the paths it names lead (GITBASE-085).
struct LookUp {
    /// The number of the operation.
    number: u64,
    /// What the agent wants, or what a person wants and the agent answered a question about.
    wanted: WantedOperation,
    /// What goes on when the agent may use what is there.
    after: AfterLookUp,
    /// Lets the look-up that began next go on when it is dropped.
    turn: Sender<()>,
}

/// What goes on once it is known that an agent may use the files that its paths lead to (GITBASE-085).
pub(crate) enum AfterLookUp {
    /// The command starts its operation, or asks first.
    Start {
        /// The documents with unsaved changes that are not saved.
        left_out: Option<BTreeSet<PathBuf>>,
    },
    /// The answer to the question whether documents are saved is followed.
    Answer {
        /// The documents that the question named.
        asked: BTreeSet<PathBuf>,
        /// The answer.
        answer: &'static str,
    },
    /// The answer to the question before an operation is followed.
    Confirm(AnsweredConfirmation),
    /// A branch is checked out although commits are on no branch, as the answer to the question about them says (GITBRANCH-033).
    LeaveCommits {
        /// What the question named.
        asked: LeavingCommitsFacts,
        /// Whether documents are saved before the operation.
        saves_documents: bool,
    },
}

/// A question before an operation (GITBASE-060) and the answer that somebody gave.
pub(crate) struct AnsweredConfirmation {
    /// What the question named.
    asked: ConfirmationFacts,
    /// Whether documents are saved before the operation.
    saves_documents: bool,
    /// The answer.
    answer: &'static str,
}

/// What was found out from a read of the repository, away from the user interface thread.
struct EndedRead {
    /// The folders with the repository's own data.
    data_folders: Vec<ClosedFolder>,
    /// The state, or nothing when it is the same as before.
    state: BackgroundDrop<Option<RepositoryState>>,
    /// The commits on no branch.
    no_branch: CountedNoBranch,
    /// The files that the language host was told of, after operations that can have changed some.
    told: Option<ToldFiles>,
}

/// An operation whose turn has come.
struct OperationTurn {
    /// Its number.
    number: u64,
    /// What to do.
    operation: GitOperation,
    /// The top folder of the repository.
    top_folder: PathBuf,
    /// The documents that have to be saved first.
    documents: Vec<DocumentEntry>,
    /// On whose behalf that is done: whoever wants it, or the agent that is responsible for it.
    origin: CommandOrigin,
    /// What runs it.
    runner: Option<Arc<dyn OperationRunner>>,
    /// Whether the user confirmed staging conflict markers (GITCONFLICT-021).
    allows_conflict_markers: bool,
}

/// What goes on before an operation runs.
struct OperationPreparation {
    /// Says for as long as it is there that files of the solution are written ([`Evaluations::note_writing`]).
    writing: Option<AgentWriting>,
    /// The saving of the documents, or `None` when it begins only once `writing` is noted on the disk (MCPOPTIONS-067).
    saving: Option<Task<Result<SavedDocuments, SaveProblem>>>,
    /// Whether the operation waits, for documents to be saved or for the note.
    has_to_wait: bool,
}

impl OperationTurn {
    /// Notes that the operation is going to write files, and begins to save its documents unless that has to be noted on the disk first.
    fn prepare(&mut self, app: &mut App) -> OperationPreparation {
        let writing = self
            .operation
            .work_tree_change(&self.top_folder)
            .and_then(|change| CommandDispatcher::run_for(app, self.origin, |writing_app| Evaluations::note_writing(writing_app, change)));
        let is_noted_first = writing.as_ref().is_some_and(AgentWriting::has_to_be_noted);
        let has_to_wait = is_noted_first || !self.documents.is_empty();
        let saving = (!is_noted_first).then(|| self.save(app));
        OperationPreparation { writing, saving, has_to_wait }
    }

    /// Begins to save the documents.
    fn save(&mut self, app: &mut App) -> Task<Result<SavedDocuments, SaveProblem>> {
        let (origin, documents) = (self.origin, mem::take(&mut self.documents));
        let purpose = SavePurpose::before(move |check_app| check_may_let_go_on(origin, check_app));
        CommandDispatcher::run_for(app, origin, |save_app| save_documents(documents, purpose, save_app))
    }
}

impl OperationPreparation {
    /// Waits until what `turn` writes is noted on the disk and its documents are saved, and returns the note of the writing, which is ended when the operation
    /// has run.
    ///
    /// # Errors
    ///
    /// Returns why the operation must not begin: its writing cannot be noted (MCPOPTIONS-067), or a document cannot be saved.
    async fn finish(self, turn: &mut OperationTurn, context: &mut AsyncApp) -> Result<Option<AgentWriting>, String> {
        let Self { mut writing, saving, .. } = self;
        let mut prepared = Evaluations::note_on_disk(&mut writing, context).await;
        if prepared.is_ok() {
            let started = saving.unwrap_or_else(|| context.update(|app| turn.save(app)));
            prepared = started.await.map(drop).map_err(SaveProblem::into_message);
        }
        if let Err(problem) = prepared {
            Evaluations::end_writing(writing, context).await;
            return Err(problem);
        }
        Ok(writing)
    }
}

/// The remote and branch that a push-like operation pushes to (GITREMOTE-042).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PushTarget {
    /// The remote's name.
    remote: String,
    /// The checked-out branch's name.
    branch: String,
}

/// Where and for what a refused push asks what to do (GITREMOTE-042).
#[derive(Debug, Clone)]
struct PushFailedContext {
    /// The folder of the solution when the push was refused.
    folder: Option<PathBuf>,
    /// The top folder of the repository.
    top_folder: PathBuf,
    /// The origin of the push.
    origin: CommandOrigin,
    /// The remote and branch of the push.
    target: PushTarget,
}

/// Whether a running read or operation has taken long enough to say so (GITBASE-022, GITBASE-031, GITBASE-032).
#[derive(Debug, Default)]
struct ServiceProgress {
    /// Whether the read that runs has taken long enough to show the progress line (GITBASE-022).
    read_is_long: bool,
    /// Whether the operation that runs has taken long enough to show the progress line (GITBASE-031).
    running_is_long: bool,
    /// Whether the operation that runs has taken long enough to be named in the message bar (GITBASE-032).
    running_is_named: bool,
}

/// What the Git Changes window shows of the operation that runs (GITBASE-031, GITBASE-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunningOperationStatus {
    /// What goes on, as the beginning of a sentence, such as `Committing`.
    pub(crate) activity: &'static str,
    /// What Git last reported about its progress, if anything (GITBASE-031).
    pub(crate) progress: Option<OperationProgress>,
    /// Whether the operation can be stopped right now.
    pub(crate) can_cancel: bool,
    /// Whether the operation has taken long enough for the progress line.
    pub(crate) is_long: bool,
    /// Whether the operation has taken long enough to be named in the message bar, with Cancel.
    pub(crate) is_named: bool,
}

impl RunningOperationStatus {
    /// Returns the text that names the operation in the status bar and the message bar, with what Git reported when it has (GITBASE-031).
    pub(crate) fn text(&self) -> String {
        self.progress.as_ref().map_or_else(|| format!("{}...", self.activity), OperationProgress::text)
    }
}

/// What the status bar showed before an operation named itself there, and the text that named it (GITBASE-031).
#[derive(Debug)]
struct NamedStatusText {
    /// What the status bar showed before.
    before: StatusMessage,
    /// The text that named the operation.
    shown_text: SharedString,
}

/// A stash that was dropped and waits in the message bar for Undo (GITSTASH-024).
#[derive(Debug, Clone, PartialEq, Eq)]
struct DroppedStash {
    /// The top folder of its repository.
    top_folder: PathBuf,
    /// The stash as it was before it was dropped.
    stash: Stash,
}

/// A branch switch that an operation does, so that Git's refusal for changes in the way can ask GITBRANCH-022.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingSwitch {
    /// The top folder of its repository.
    top_folder: PathBuf,
    /// The branch to check out or rebase onto; for a branch of a server, its name as the picker shows it.
    branch: String,
    /// Which of the two.
    kind: SwitchKind,
    /// The local branch that checking out a branch of a server makes, when it makes one (GITBRANCH-023).
    local_branch: Option<String>,
}

/// The stash whose details the tool window shows (GITSTASH-026).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ViewedStash {
    /// The top folder of its repository.
    top_folder: PathBuf,
    /// The stash as it was when its details were opened.
    stash: Stash,
}

/// When something changed that was not read yet.
#[derive(Debug, Clone, Copy)]
struct Changes {
    /// The time of the first change.
    first: Instant,
    /// The time of the last one.
    last: Instant,
}

impl GitService {
    /// Creates the service for the repository of `solution`, which reads again when one of `documents` is saved, and registers its commands,
    /// states and settings.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when there is a service already.
    pub fn create(
        options: GitServiceOptions,
        solution: &Entity<SolutionService>,
        documents: &Entity<DocumentWell>,
        app: &mut App,
    ) -> Result<Entity<Self>, CommandError> {
        let GitServiceOptions { reader, operation_runner, message_folder, folder_watch, program_starter, author_image_downloader } = options;
        let marks_reader = Arc::clone(&reader);
        let output = OutputService::register(app, OUTPUT_NAME).ok();
        let setup = ServiceSetup { reader, operation_runner, message_folder, folder_watch, program_starter, output, author_image_downloader };
        let service = app.new(|context: &mut Context<'_, Self>| Self::new_service(setup, solution, documents, context));
        Self::follow_renames(&service, app);
        Self::register_parts(&service, app, marks_reader)?;
        service.update(app, Self::start_repository_scan);
        service.update(app, |this, context| this.follow_solution(solution, context));
        Ok(service)
    }

    /// Returns the service of a newly opened application, with `setup` as what it works with.
    #[expect(clippy::too_many_lines, reason = "creating the service sets up all its parts in one place, which reads best in order")]
    fn new_service(setup: ServiceSetup, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let ServiceSetup { reader, operation_runner, message_folder, folder_watch, program_starter, output, author_image_downloader } = setup;
        let (followed_folders, wanted_folders) = async_channel::unbounded();
        let subscriptions = Self::subscriptions(context, solution, documents);
        let guard = ReadingGuard::new(Evaluations::gate(context), Arc::clone(&reader));
        Self {
            guard,
            waits_for_person: false,
            next_read: NextRead::OfRustide,
            reader,
            folder: None,
            state: Arc::new(RepositoryState::NoSolution),
            shown_top_folder: None,
            state_number: 0,
            refs_epoch: 0,
            read: None,
            is_refresh_wanted: false,
            changes: None,
            pause: None,
            last_read: None,
            unsaved_documents: Vec::new(),
            documents: documents.clone(),
            operation_runner,
            operations: OperationList::default(),
            untold_operations: UntoldOperations::default(),
            prepared_count: 0,
            last_look_up: None,
            question: None,
            operation_task: None,
            naming: None,
            status_texts: None,
            closing: None,
            idle_waiters: Vec::new(),
            identity: IdentityState::default(),
            bar_message: None,
            conflict_baseline: BTreeMap::new(),
            open_comparisons: Vec::new(),
            open_annotations: OpenAnnotations::new(),
            followed_comparisons: Vec::new(),
            confirmed_marker_stages: BTreeSet::new(),
            running_push_target: None,
            running_merge: None,
            remotes: RemotesState::default(),
            messages: CommitMessages::new(message_folder, context.background_executor()),
            selected_rows: SelectedRows::default(),
            progress: ServiceProgress::default(),
            read_progress: None,
            bar_naming: None,
            output,
            loading: None,
            writing: None,
            followed_folders,
            _following: context.spawn(async move |service, task_context| follow_changes(service, folder_watch, wanted_folders, task_context).await),
            _subscriptions: subscriptions,
            program_starter,
            amend: AmendState::default(),
            running_changed_paths: Vec::new(),
            filter_text: String::new(),
            pending_rename: None,
            rename_epoch: 0,
            chosen_repository: None,
            solution_repository: None,
            known_repositories: Vec::new(),
            repository_scan: None,
            is_repository_picker_open: false,
            branch_read: None,
            branches: BranchesData::default(),
            picker: BranchPickerState::default(),
            branch_dialog: None,
            pending_deleted_branch: None,
            branch_picker_view: None,
            branch_box_bounds: ToolbarButtonBounds::default(),
            selected_stash: None,
            dropped_stash: None,
            pending_drop: None,
            pending_switch: None,
            refused_switch: None,
            viewed_stash: None,
            commit_files: CommitFilesState::default(),
            commit_files_generation: 0,
            reset_count: None,
            no_branch_count: None,
            known_history: None,
            pending_undo: None,
            git_repository_window: None,
            author_pictures: AuthorPictures::default(),
            author_image_downloader,
        }
    }

    /// Returns the subscriptions of the service to `solution`, `documents` and the end of the application.
    fn subscriptions(context: &mut Context<'_, Self>, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) -> Vec<Subscription> {
        vec![
            context.observe(solution, |this, changed_solution, context| this.follow_solution(&changed_solution, context)),
            context.observe(documents, |this, changed_documents, context| this.follow_documents(&changed_documents, context)),
            // Nobody waits for a read when Rustide exits (GITBASE-095). This also writes a message that was changed after `finish_operations`, or when the
            // operating system ends Rustide, where that gets no further.
            context.on_app_quit(|this, _| {
                this.read = None;
                let written = this.messages.order_writes();
                async move {
                    let _closed = written.recv().await;
                }
            }),
            context.observe_global::<RecentSolutions>(Self::start_repository_scan),
            context.observe_global::<SettingsRegistry>(|this, context| this.guard.set_may_run_programs(AgentPermissions::is_on(context, &RUN_PROGRAMS))),
        ]
    }

    /// Registers the parts of the Git feature that work with `service`: its commands, settings, states, status bar items, menu, the Solution Explorer's
    /// provider (GITLINK-001, GITLINK-002), and its change marks provider, which reads committed files with `reader`.
    fn register_parts(service: &Entity<Self>, app: &mut App, reader: Arc<dyn RepositoryReader>) -> Result<(), CommandError> {
        Self::register_commands(service, app)?;
        register_repository_picker(service, app)?;
        Self::register_branch_picker(service, app);
        register_git_settings(app);
        Self::register_states(service, app);
        register_git_status_bar(app, service);
        register_git_menu(app, service)?;
        register_compare_with_unmodified(app, service)?;
        register_annotate(app, service)?;
        register_compare_with_previous(app, service)?;
        register_compare_conflict(app, service)?;
        register_merge_commands(app, service)?;
        register_conflict_bars(app, service)?;
        register_undo_difference(app, service)?;
        register_peek_difference(app, service)?;
        register_range_commands(app, service)?;
        register_copy_permalink(app, service)?;
        register_compared_commits(app, service)?;
        register_commit_files(app)?;
        register_tabs_that_return(app, service);
        if let Err(reason) = register_merge_state(app) {
            tracing::error!(%reason, "the state of the merge editor could not be registered");
        }
        if let Err(reason) = register_compared_commits_state(app) {
            tracing::error!(reason, "the state of compared commits could not be registered");
        }
        if let Err(error) = solution_explorer_provider::register(app, service) {
            tracing::warn!(%error, "the Solution Explorer shows nothing of Git");
        }
        if let Err(error) = solution_explorer_provider::register_editor_rows(app, service) {
            tracing::warn!(%error, "the editor's context menu shows nothing of Git");
        }
        Self::register_exit(service, app);
        let guard = Arc::clone(&service.read(app).guard);
        change_marks::register(app, service, reader, guard);
        Ok(())
    }

    /// Tells the service about renames that Rustide reports (GITCHANGES-066).
    fn follow_renames(service: &Entity<Self>, app: &mut App) {
        let renamed = service.downgrade();
        RenamedFiles::follow(app, move |old, new, report_app| {
            if renamed.update(report_app, |this, context| this.note_rename(old, new, context)).is_err() {
                tracing::debug!("a rename was reported after the Git service was gone");
            }
        });
    }

    /// Returns whether a read is running, or it is looked up whether one has to wait (GITBASE-103).
    pub const fn is_reading(&self) -> bool {
        self.read.is_some()
    }

    /// Returns the top folder of the repository, also while its state is still read, when it is known by then (GITLINK-025). There is none once it was read and
    /// cannot be used.
    pub(crate) fn known_top_folder(&self) -> Option<&Path> {
        if let Some(snapshot) = self.state.snapshot() {
            return Some(&snapshot.top_folder);
        }
        match *self.state {
            RepositoryState::Reading | RepositoryState::NotRead => self.chosen_repository.as_deref().or(self.solution_repository.as_deref()),
            RepositoryState::NoSolution | RepositoryState::Read { .. } => None,
        }
    }

    /// Returns what is known about the repository. Whoever shows it observes the service, or reads it anew each time.
    pub(crate) fn state(&self) -> &RepositoryState {
        &self.state
    }

    /// Returns the number of the state, which grows with each new one (GITBASE-094).
    pub(crate) const fn state_number(&self) -> u64 {
        self.state_number
    }

    /// Returns the number that grows when an operation succeeded, so that what shows branches and tags reads them again (GITHISTORY-090).
    pub(crate) const fn refs_epoch(&self) -> u64 {
        self.refs_epoch
    }

    /// Returns the documents, among which the Git Repository window opens as a tab (GITHISTORY-001).
    pub(crate) fn documents_well(&self) -> Entity<DocumentWell> {
        self.documents.clone()
    }

    /// Returns what reads the repository in the background, for the Git Repository window's history and branches (GITHISTORY-037).
    pub(crate) fn repository_reader(&self) -> Arc<dyn RepositoryReader> {
        Arc::clone(&self.reader)
    }

    /// Returns what tells whether Rustide may read by itself (GITBASE-103).
    pub(crate) fn reading_guard(&self) -> Arc<ReadingGuard> {
        Arc::clone(&self.guard)
    }

    /// Returns the downloaded picture of the author with `email`, if one arrived (GITHISTORY-035).
    pub(crate) fn author_picture(&self, email: &str) -> Option<Arc<Image>> {
        self.author_pictures.picture(email)
    }

    /// Asks for the pictures of the authors and committers of `commits` that were not asked for yet, away from the user interface thread, unless downloading
    /// author images is off (GITHISTORY-035). For an address that is not a GitHub noreply address, GitHub's public commit API is asked about up to three of
    /// the person's commits first when a remote is on github.com; Gravatar is asked when GitHub gives no picture.
    pub(crate) fn request_author_pictures(&mut self, commits: &[AuthorPictureCommit], context: &mut Context<'_, Self>) {
        if !SettingsRegistry::get(context, &DOWNLOAD_AUTHOR_IMAGES) {
            return;
        }
        let Some(downloader) = self.author_image_downloader.as_ref().map(Arc::clone) else { return };
        let github = github_repository(self.state.snapshot().map_or(&[][..], |snapshot| snapshot.remotes.as_slice()));
        let mut ids_by_email: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for commit in commits {
            for email in [&commit.author_email, &commit.committer_email] {
                let Some(email) = normalized_email(email) else { continue };
                let ids = ids_by_email.entry(email).or_default();
                if ids.last() != Some(&commit.id) {
                    ids.push(commit.id.clone());
                }
            }
        }
        let mut requests: Vec<(String, PictureAddress)> = Vec::new();
        for commit in commits {
            for email in [&commit.author_email, &commit.committer_email] {
                if let Some(request) = self.author_pictures.request(email) {
                    requests.push(request);
                }
            }
        }
        for (key, address) in requests {
            let candidates = ids_by_email.get(&key).map_or_else(Vec::new, |ids| candidate_commit_ids(ids));
            let service = context.weak_entity();
            let downloader = Arc::clone(&downloader);
            let github = github.clone();
            let lookup_key = key.clone();
            context
                .spawn(async move |_, task_context: &mut AsyncApp| {
                    let picture = task_context
                        .background_spawn(async move {
                            match address {
                                PictureAddress::Direct(url) => downloader.download(&url).ok().and_then(picture_from_bytes),
                                PictureAddress::Gravatar(fallback) => {
                                    let avatar_url =
                                        github.as_ref().and_then(|repository| github_avatar_url(downloader.as_ref(), repository, &candidates, &lookup_key));
                                    let picture = avatar_url.and_then(|url| downloader.download(&url).ok().and_then(picture_from_bytes));
                                    picture.or_else(|| downloader.download(&fallback).ok().and_then(picture_from_bytes))
                                }
                            }
                        })
                        .await;
                    if service
                        .update(task_context, |this, update_context| {
                            this.author_pictures.store(&key, picture);
                            update_context.notify();
                        })
                        .is_err()
                    {
                        tracing::debug!("the Git service was gone before a picture of an author arrived");
                    }
                })
                .detach();
        }
    }

    /// Returns the place in the repository of the changed file that the Git Changes window has selected, for View History (GITCHANGES-083).
    pub(crate) fn selected_change_place(&self) -> Option<RepositoryPath> {
        self.state.snapshot()?;
        let selected = match self.selected_rows.last_focused {
            Some(ChangeSection::Changes) => self.selected_rows.changes.as_ref(),
            Some(ChangeSection::Staged) => self.selected_rows.staged.as_ref(),
            _ => self.selected_rows.changes.as_ref().or(self.selected_rows.staged.as_ref()),
        }?;
        match selected {
            SelectedPath::Repository => None,
            SelectedPath::At(path) => Some(path.clone()),
        }
    }

    /// Returns the repositories Rustide knows about, in the order the repository picker lists them (GITBAR-013).
    pub(crate) fn known_repositories(&self) -> &[KnownRepository] {
        &self.known_repositories
    }

    /// Returns whether the repository picker is open (GITBAR-013).
    pub(crate) const fn is_repository_picker_open(&self) -> bool {
        self.is_repository_picker_open
    }

    /// Returns whether `top_folder` is the repository that the Git parts show now (GITBAR-013).
    pub(crate) fn is_active_repository(&self, top_folder: &Path) -> bool {
        if let Some(chosen) = &self.chosen_repository {
            return is_same_repository(chosen, top_folder);
        }
        if let Some(snapshot) = self.state.snapshot() {
            return is_same_repository(&snapshot.top_folder, top_folder);
        }
        self.solution_repository.as_ref().is_some_and(|solution| is_same_repository(solution, top_folder))
    }

    /// Returns the state `git.repositories` (GITBAR-013).
    pub(crate) fn repositories_json(&self) -> Value {
        let repositories: Vec<Value> = self
            .known_repositories
            .iter()
            .map(|known| json!({ "name": known.name, "path": known.top_folder.to_string_lossy(), "isActive": self.is_active_repository(&known.top_folder) }))
            .collect();
        json!({ "repositories": repositories, "isPickerOpen": self.is_repository_picker_open })
    }

    /// Opens the repository picker and looks for the repositories Rustide knows about anew (GITBAR-013).
    pub(crate) fn show_repository_picker(&mut self, context: &mut Context<'_, Self>) {
        self.start_repository_scan(context);
        if !self.is_repository_picker_open {
            self.is_repository_picker_open = true;
            context.notify();
        }
    }

    /// Closes the repository picker (GITBAR-013).
    pub(crate) fn close_repository_picker(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.is_repository_picker_open {
            return Err("The repository picker is not open.".to_owned());
        }
        self.is_repository_picker_open = false;
        context.notify();
        Ok(())
    }

    /// Switches the Git parts to the repository whose top folder is at `path`, which has to be absolute and known to Rustide (GITBAR-013, GITBASE-093).
    /// Choosing the solution's own repository switches back to it; choosing another repository closes the picker and reads it anew. An agent is refused a
    /// repository other than the solution's own whose top folder lies outside the folders it may use, before anything is said about what is there
    /// (GITBASE-085).
    pub(crate) fn switch_repository(&mut self, path: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let requested = Path::new(path);
        if !requested.is_absolute() {
            return Err(format!("The path has to be absolute, and \"{path}\" is not."));
        }
        let is_own = self.solution_repository.as_ref().is_some_and(|own| is_same_repository(own, requested));
        if !is_own {
            FileAccess::now(context).check(requested, None)?;
        }
        if self.folder.is_none() {
            return Err("No solution is open.".to_owned());
        }
        let Some(known) = self.known_repositories.iter().find(|known| is_same_repository(&known.top_folder, requested)).cloned() else {
            return Err(format!("There is no repository known to Rustide at {path}."));
        };
        self.is_repository_picker_open = false;
        let is_solution_repository = self.solution_repository.as_ref().is_some_and(|top| is_same_repository(top, &known.top_folder));
        let chosen = if is_solution_repository { None } else { Some(known.top_folder.clone()) };
        let is_same_chosen = match (&self.chosen_repository, &chosen) {
            (None, None) => true,
            (Some(one), Some(other)) => is_same_repository(one, other),
            (None, Some(_)) | (Some(_), None) => false,
        };
        if is_same_chosen && self.state.snapshot().is_some_and(|snapshot| is_same_repository(&snapshot.top_folder, &known.top_folder)) {
            context.notify();
            return Ok(());
        }
        self.chosen_repository = chosen;
        self.show_repository(&known.top_folder, context);
        Ok(())
    }

    /// Returns the text of the message box, as it was typed (GITCHANGES-030).
    pub fn commit_message(&self) -> &str {
        self.messages.text()
    }

    /// Returns whether the Amend check box is ticked (GITCHANGES-070).
    pub(crate) const fn is_amend_checked(&self) -> bool {
        self.amend.is_checked
    }

    /// Returns whether amending takes effect now: the box is ticked, there is a commit and no merge or the like is in progress (GITCHANGES-070,
    /// GITCHANGES-073).
    pub(crate) fn is_amend_effective(&self) -> bool {
        self.amend.is_checked && self.state.snapshot().is_some_and(|snapshot| snapshot.commit.is_some() && snapshot.ongoing_operation.is_none())
    }

    /// Returns the short id of the commit that amending replaces, while the box is ticked (GITCHANGES-071).
    pub(crate) fn amend_commit_id(&self) -> Option<String> {
        let snapshot = self.state.snapshot()?;
        if !self.amend.is_checked || snapshot.commit.is_none() || snapshot.ongoing_operation.is_some() {
            return None;
        }
        Some(
            snapshot
                .last_commit
                .as_ref()
                .map_or_else(|| snapshot.commit.as_deref().unwrap_or_default().chars().take(8).collect(), |last| last.short_id.clone()),
        )
    }

    /// Returns why the Amend check box cannot be toggled right now, or `Ok(())` when it can (GITCHANGES-073).
    pub(crate) fn check_toggle_amend(&self) -> Result<(), String> {
        let snapshot = self.state.usable_snapshot()?;
        if snapshot.commit.is_none() {
            return Err("There are no commits to amend.".to_owned());
        }
        if snapshot.ongoing_operation.is_some() {
            return Err("A merge or the like is in progress, so a commit cannot be amended.".to_owned());
        }
        Ok(())
    }

    /// Ticks or unticks the Amend check box (GITCHANGES-070, GITCHANGES-071).
    fn toggle_amend(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_toggle_amend()?;
        if self.amend.is_checked {
            self.amend.is_checked = false;
            if let Some(filled) = self.amend.auto_message.take()
                && self.messages.text() == filled
            {
                let _is_set = self.messages.set_text("");
                self.write_messages_soon(context);
            }
        } else {
            self.amend.is_checked = true;
            self.amend.auto_message = None;
            if self.messages.text().is_empty()
                && let Some(last) = self.state.snapshot().and_then(|snapshot| snapshot.last_commit.as_ref())
            {
                let text = last.message.trim_end_matches(['\r', '\n']).to_owned();
                if self.messages.set_text(&text) {
                    self.amend.auto_message = Some(text);
                    self.write_messages_soon(context);
                }
            }
        }
        context.notify();
        Ok(())
    }

    /// Notes the text of the filter box of the sections, which Stage All and Unstage All act on (GITCHANGES-060).
    pub(crate) fn set_filter_text(&mut self, text: &str) {
        text.clone_into(&mut self.filter_text);
    }

    /// Opens the repository's folder in the file manager of the operating system, away from the user interface thread (GITREMOTE-022).
    pub(crate) fn open_in_file_manager(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_folder_with(true, context)
    }

    /// Opens a terminal in the repository's folder, away from the user interface thread (GITREMOTE-022).
    pub(crate) fn open_in_terminal(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_folder_with(false, context)
    }

    /// Starts the file manager or a terminal for the repository's folder, and says so in the message bar when it cannot (GITREMOTE-022).
    fn open_folder_with(&mut self, is_file_manager: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let folder = self.state.usable_snapshot()?.top_folder.clone();
        let starter = Arc::clone(&self.program_starter);
        let failed_text = if is_file_manager { "The file manager could not be started" } else { "The terminal could not be started" };
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let result = task_context
                    .background_spawn(async move { if is_file_manager { starter.open_in_file_manager(&folder) } else { starter.open_in_terminal(&folder) } })
                    .await;
                if let Err(error) = result {
                    let text = format!("{failed_text}: {error}");
                    let _is_updated = service.update(task_context, |this, update_context| {
                        this.bar_message = Some(BarMessage::warning(text));
                        update_context.notify();
                    });
                }
            })
            .detach();
        Ok(())
    }

    /// Notes that Rustide renamed a file from `old` to `new`, so that the message bar can offer to stage the rename (GITCHANGES-066).
    fn note_rename(&mut self, old: &Path, new: &Path, context: &mut Context<'_, Self>) {
        self.rename_epoch = self.rename_epoch.saturating_add(1);
        let epoch = self.rename_epoch;
        self.pending_rename = Some(PendingRename { old: old.to_path_buf(), new: new.to_path_buf(), epoch });
        if self.folder.is_some() {
            self.note_change(context);
        }
        context.notify();
    }

    /// Returns whether the read that runs has taken long enough for the Git Changes window to show its progress line (GITBASE-022).
    pub(crate) const fn read_is_long(&self) -> bool {
        self.progress.read_is_long
    }

    /// Returns what is known of the operation that runs in the shown repository, for the progress line and the message bar of the Git Changes window
    /// (GITBASE-015, GITBASE-031, GITBASE-032).
    pub(crate) fn running_operation(&self) -> Option<RunningOperationStatus> {
        let started = self.operations.running()?;
        if !self.is_current_repository(&started.top_folder) {
            return None;
        }
        Some(RunningOperationStatus {
            activity: started.kind.activity(),
            progress: self.operations.running_progress().cloned(),
            can_cancel: self.check_can_cancel().is_ok(),
            is_long: self.progress.running_is_long,
            is_named: self.progress.running_is_named,
        })
    }

    /// Returns what the message bar says, if there is a message (GITBASE-034).
    pub(crate) const fn bar_message(&self) -> Option<&BarMessage> {
        self.bar_message.as_ref()
    }

    /// Takes note of the rows that the Git Changes window has selected (GITCHANGES-090).
    pub(crate) fn set_selected_rows(&mut self, selected: SelectedRows) {
        self.selected_rows = selected;
    }

    /// Shows `text` in the message bar as information, as the Git Changes window does for a deleted file (GITCHANGES-054).
    pub(crate) fn show_information(&mut self, text: impl Into<String>, context: &mut Context<'_, Self>) {
        self.bar_message = Some(BarMessage::information(text));
        context.notify();
    }

    /// Returns why the Commit button cannot run right now, or `Ok(())` when it can (GITCHANGES-035, GITCHANGES-036). It is the reason that the
    /// command's check would give, for the command that the button runs in the current state.
    pub(crate) fn commit_problem(&self, app: &App) -> Result<(), String> {
        self.check_command(self.commit_button_command(), app)
    }

    /// Returns the tooltip of the Commit button, when it has one: only while it is disabled because new files would be left out
    /// (GITCHANGES-007, GITCHANGES-036).
    pub(crate) fn commit_tooltip(&self, app: &App) -> Option<String> {
        self.command_problem(self.commit_button_command(), app).and_then(OperationProblem::only_new_files_sentence)
    }

    /// Returns the commit command that the Commit button runs now: Commit Staged while something is staged or a merge waits, else Commit All (GITCHANGES-034).
    pub(crate) fn commit_button_command(&self) -> OperationCommand {
        if self.state.should_commit_staged() { OperationCommand::CommitStaged } else { OperationCommand::CommitAll }
    }

    /// Ends the read that runs, and returns what is ready when no operation runs or waits any more, after ten seconds at the latest, and the unfinished commit
    /// messages are kept. Rustide waits for it when it exits (GITBASE-095). An operation that takes longer is left to finish by itself.
    pub fn finish_operations(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        self.read = None;
        self.pause = None;
        if self.state.snapshot().is_none() {
            self.drop_waiting_operations(None);
        }
        // An operation can use up all the time there is, so the messages do not wait for it.
        let written_first = self.messages.order_writes();
        let (waiter, idle) = async_channel::bounded::<()>(1);
        let timer = context.background_executor().timer(EXIT_PATIENCE);
        let late_waiter = waiter.clone();
        let patience = context.background_spawn(async move {
            timer.await;
            late_waiter.close();
        });
        self.idle_waiters.push(waiter);
        self.release_waiters();
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let _closed = idle.recv().await;
            drop(patience);
            let _written_first = written_first.recv().await;
            if let Ok(written) = service.update(task_context, |this, _| this.messages.order_writes()) {
                let _written = written.recv().await;
            }
        })
    }

    /// Reads the repository again soon, because Rustide's window became active: the user may have done something elsewhere, such as installing Git
    /// (GITBASE-005, GITBASE-011).
    pub fn window_activated(&mut self, context: &mut Context<'_, Self>) {
        if self.folder.is_some() {
            self.note_change(context);
        }
    }

    /// Registers the commands, and the permission that some of them need. They do not keep `service` alive.
    fn register_commands(service: &Entity<Self>, app: &mut App) -> Result<(), CommandError> {
        CommandDispatcher::register(app, Command::new(REFRESH, "Refresh"), Some(handler(service, |this, _, context| this.refresh_as_asked(context))))?;
        AgentPermissions::register(app, COMMIT_ENTRY)?;
        register_saving_questions(app)?;
        register_change_questions(app)?;
        register_merge_questions(app)?;
        register_history_questions(app)?;
        register_stash_questions(app)?;
        register_server_questions(app)?;
        for command in OperationCommand::ALL {
            Self::register_operation_command(service, command, app)?;
        }
        let toggle_amend = Command::new(TOGGLE_AMEND, "Amend").with_agent_access(NEEDS_COMMIT);
        CommandDispatcher::register(app, toggle_amend, Some(handler(service, |this, _, context| this.toggle_amend(context))))?;
        set_check(app, TOGGLE_AMEND, service, |this, _| this.check_toggle_amend());
        let set_message = Command::new(SET_COMMIT_MESSAGE, "Set Commit Message").with_parameters(MESSAGE_TEXT);
        let set_text = |this: &mut Self, arguments: &CommandArguments, context: &mut Context<'_, Self>| {
            this.set_message(arguments.get("text").unwrap_or_default(), context)
        };
        CommandDispatcher::register(app, set_message, Some(handler(service, set_text)))?;
        CommandDispatcher::register(app, Command::new(CLOSE_MESSAGE, "Close Message"), Some(handler(service, |this, _, context| this.close_message(context))))?;
        set_check(app, CLOSE_MESSAGE, service, |this, _| this.check_message());
        let cancel = Command::new(CANCEL_OPERATION, "Cancel").with_agent_access(NEEDS_COMMIT);
        CommandDispatcher::register(app, cancel, Some(handler(service, |this, _, context| this.cancel_operation(context))))?;
        set_check(app, CANCEL_OPERATION, service, |this, _| this.check_can_cancel());
        register_identity_commands(service, app)?;
        let commit_files = Command::new(COMMIT_FILES, "Commit Files").with_parameters(COMMIT_ARGUMENT);
        CommandDispatcher::register(app, commit_files, Some(handler(service, Self::start_commit_files)))?;
        register_branch_commands(service, app)?;
        register_remotes_commands(service, app)?;
        let manage_remotes = Command::new(MANAGE_REMOTES, "Manage Remotes...")
            .with_icon("gear")
            .with_agent_access(rustide_commands::AgentAccess::UserOnly { reason: "Only the user can change the remotes of a repository." });
        CommandDispatcher::register(app, manage_remotes, Some(handler(service, |this, _, context| this.open_remotes_dialog(context))))?;
        set_check(app, MANAGE_REMOTES, service, |this, _| this.check_manage_remotes());
        let open_browser = Command::new(OPEN_IN_BROWSER, "Open in Browser")
            .with_icon("web-root-folder")
            .with_agent_access(rustide_commands::AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
        CommandDispatcher::register(app, open_browser, Some(handler(service, |this, _, context| this.open_in_browser(context))))?;
        set_check(app, OPEN_IN_BROWSER, service, |this, _| this.check_open_in_browser());
        let showing_browser = service.downgrade();
        CommandDispatcher::set_visibility(
            app,
            OPEN_IN_BROWSER,
            Rc::new(move |visible_app: &App| {
                showing_browser
                    .upgrade()
                    .is_some_and(|entity| entity.read(visible_app).state().usable_snapshot().is_ok_and(|snapshot| snapshot.web_page_url().is_some()))
            }),
        );
        let toggle_action = Command::new(TOGGLE_TOOLBAR_ACTION, "Show Toolbar Actions").with_parameters(TOOLBAR_ACTION);
        CommandDispatcher::register(app, toggle_action, Some(handler(service, |_, arguments, context| Self::toggle_toolbar_action(arguments, context))))?;
        Ok(())
    }

    /// Registers one command that starts an operation, its checks and the permissions an agent needs for it.
    fn register_operation_command(service: &Entity<Self>, command: OperationCommand, app: &mut App) -> Result<(), CommandError> {
        let started = service.downgrade();
        let start: MaybeStartingCommandHandler = Rc::new(move |arguments, handler_app| {
            started.update(handler_app, |this, context| this.run_command(command, arguments, context)).unwrap_or_else(|error| Err(error.to_string()))
        });
        CommandDispatcher::register_maybe_starting(app, command.command(), start)?;
        set_check(app, command.command().id, service, move |this, check_app| {
            this.check_difference_command(command, check_app)?;
            this.check_merge_command(command, check_app)?;
            this.check_can_run(command, check_app)
        });
        Self::set_operation_agent_needs(service, app, command);
        Ok(())
    }

    /// Tells the command registry which permissions an agent needs for `command`, for the commands whose needs depend on the state or differ from the
    /// ones the command names when it is registered.
    #[expect(clippy::too_many_lines, reason = "the dynamic permissions of the commands that depend on the state are set in one place")]
    fn set_operation_agent_needs(service: &Entity<Self>, app: &mut App, command: OperationCommand) {
        match command {
            OperationCommand::IgnoreAndUntrack | OperationCommand::IgnoreFile | OperationCommand::IgnoreExtension => {
                let needing = service.downgrade();
                let needs: CommandAgentNeeds = Rc::new(move |arguments, needs_app| {
                    let Some(git) = needing.upgrade() else { return Ok(vec![&CHANGE_CLOSED_FILES]) };
                    git.read(needs_app).agent_needs(command, arguments, needs_app)
                });
                CommandDispatcher::set_agent_needs(app, command.command().id, needs);
            }
            OperationCommand::DeleteRemoteBranch => {
                let needing = service.downgrade();
                let needs: CommandAgentNeeds = Rc::new(move |arguments, needs_app| {
                    let Some(git) = needing.upgrade() else { return Ok(delete_branch_agent_needs(None, None, None)) };
                    let git = git.read(needs_app);
                    Ok(delete_branch_agent_needs(git.state.snapshot(), git.branches.listing(), arguments.get("branch")))
                });
                CommandDispatcher::set_agent_needs(app, command.command().id, needs);
            }
            OperationCommand::KeepCurrent | OperationCommand::TakeIncoming => {
                let needing = service.downgrade();
                let needs: CommandAgentNeeds = Rc::new(move |arguments, needs_app| {
                    let Some(git) = needing.upgrade() else { return Ok(Vec::new()) };
                    git.read(needs_app).agent_needs(command, arguments, needs_app)
                });
                CommandDispatcher::set_agent_needs(app, command.command().id, needs);
            }
            OperationCommand::Stage
            | OperationCommand::StageAll
            | OperationCommand::Unstage
            | OperationCommand::UnstageAll
            | OperationCommand::StageDifference
            | OperationCommand::UnstageDifference
            | OperationCommand::CommitAll
            | OperationCommand::CommitStaged
            | OperationCommand::SetIdentity
            | OperationCommand::UndoChanges
            | OperationCommand::AcceptMerge
            | OperationCommand::DeleteChangedFile
            | OperationCommand::StageRename
            | OperationCommand::Fetch
            | OperationCommand::Pull
            | OperationCommand::Push
            | OperationCommand::PushTags
            | OperationCommand::Sync
            | OperationCommand::ForcePush
            | OperationCommand::CommitAndPush
            | OperationCommand::CommitAndSync
            | OperationCommand::AbortOperation
            | OperationCommand::ContinueOperation
            | OperationCommand::SkipCommit
            | OperationCommand::AddRemote
            | OperationCommand::EditRemote
            | OperationCommand::RemoveRemote
            | OperationCommand::StashAll
            | OperationCommand::StashAllKeepStaged
            | OperationCommand::ApplyStash
            | OperationCommand::PopStash
            | OperationCommand::DropStash
            | OperationCommand::DropAllStashes
            | OperationCommand::RestoreDroppedStash
            | OperationCommand::MergeBranch
            | OperationCommand::RebaseBranch
            | OperationCommand::CheckoutBranch
            | OperationCommand::CheckoutRemoteBranch
            | OperationCommand::NewBranch
            | OperationCommand::RenameBranch
            | OperationCommand::DeleteBranch
            | OperationCommand::RestoreBranch
            | OperationCommand::CheckoutCommit
            | OperationCommand::RevertCommit
            | OperationCommand::ResetBranch
            | OperationCommand::CherryPickCommit
            | OperationCommand::SquashCommits
            | OperationCommand::NewTag
            | OperationCommand::DeleteTag
            | OperationCommand::PushTag
            | OperationCommand::UnsetUpstream
            | OperationCommand::AmendMessage
            | OperationCommand::UndoBranchChange => {}
        }
    }

    /// Returns the path in conflict that Keep Current or Take Incoming acts on, from the `path` argument or the selected row of Unmerged Changes
    /// (GITCONFLICT-022, GITCONFLICT-050).
    pub(crate) fn conflict_target_path(&self, path: Option<&str>) -> Option<RepositoryPath> {
        let snapshot = self.state.snapshot()?;
        match path {
            Some(text) => snapshot.named_place(text).ok().flatten(),
            None => match self.selected_rows.unmerged.as_ref()? {
                SelectedPath::At(selected_path) => Some(selected_path.clone()),
                SelectedPath::Repository => None,
            },
        }
    }

    /// Returns why the remotes dialog cannot open now, if so.
    fn check_manage_remotes(&self) -> Result<(), String> {
        self.state.usable_snapshot().map(drop)
    }

    /// Opens the dialog for the repository's remotes (GITREMOTE-060).
    fn open_remotes_dialog(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_manage_remotes()?;
        self.show_remotes_dialog(context).map_err(|error| error.to_string())
    }

    /// Returns why Open in Browser cannot run now, if so (GITREMOTE-021).
    fn check_open_in_browser(&self) -> Result<(), String> {
        let snapshot = self.state.usable_snapshot()?;
        if snapshot.web_page_url().is_some() { Ok(()) } else { Err("The repository's remote has no web page.".to_owned()) }
    }

    /// Opens the repository's page at its hosting service in the system's browser, away from the user interface thread (GITREMOTE-021).
    fn open_in_browser(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let url = self
            .check_open_in_browser()
            .and_then(|()| self.state.usable_snapshot()?.web_page_url().ok_or_else(|| "The repository's remote has no web page.".to_owned()))?;
        let starter = Arc::clone(&self.program_starter);
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let result = task_context.background_spawn(async move { starter.open_in_browser(&url) }).await;
                if let Err(error) = result {
                    let text = format!("The browser could not be started: {error}");
                    let _is_updated = service.update(task_context, |this, update_context| {
                        this.bar_message = Some(BarMessage::warning(text));
                        update_context.notify();
                    });
                }
            })
            .detach();
        Ok(())
    }

    /// Shows or hides the toolbar button that the `action` argument names (GITREMOTE-002).
    fn toggle_toolbar_action(arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let action = arguments.get("action").unwrap_or_default().trim().to_ascii_lowercase();
        let setting: Setting<bool> = match action.as_str() {
            "fetch" => SHOW_TOOLBAR_FETCH,
            "pull" => SHOW_TOOLBAR_PULL,
            "push" => SHOW_TOOLBAR_PUSH,
            "sync" => SHOW_TOOLBAR_SYNC,
            _ => return Err(format!("{action} is not a toolbar action. Use fetch, pull, push or sync.")),
        };
        let is_shown = SettingsRegistry::get(context, &setting);
        SettingsRegistry::set(context, &setting, !is_shown);
        context.notify();
        Ok(())
    }

    /// Creates the view of the branch picker and registers it as an overlay of the main window (GITBRANCH-001).
    fn register_branch_picker(service: &Entity<Self>, app: &mut App) {
        let picker = app.new(|context| BranchPicker::new(service, context));
        service.update(app, |this, _| this.branch_picker_view = Some(picker.clone()));
        if let Err(error) = register_branch_picker_overlay(app, &picker) {
            tracing::warn!(%error, "the branch picker is not shown");
        }
    }

    /// Registers the states. They do not keep `service` alive.
    #[expect(clippy::too_many_lines, reason = "the states of the Git feature are registered together so that their ids and parts can be compared")]
    fn register_states(service: &Entity<Self>, app: &mut App) {
        let shown = service.downgrade();
        let reader = Rc::new(move |reader_app: &App| shown.upgrade().map(|upgraded| upgraded.read(reader_app)).map_or_default(Self::to_repository_json));
        let repository = StateRegistry::register(
            app,
            "git.repository",
            "The Git repository of the open solution: whether it can be used, its branch, the commits that only one side has, the merge or the like in progress and the numbers of changed files. runningOperation is what Rustide is doing with it right now. operations tells how the last 20 operations went: each has the number that its command returned, and its result is running, succeeded, failed or cancelled. message is what the message bar says. waitsForPerson is there, and true, only while the repository was not read again, because an AI agent changed files and Git would run a program that lies among them, so the state is old until a person refreshes.",
            reader,
        );
        let listed = service.downgrade();
        let files_reader = Rc::new(move |reader_app: &App, part: StatePart| {
            listed.upgrade().map(|upgraded| upgraded.read(reader_app)).map_or_default(|this| this.state.to_files_json(this.state_number, part))
        });
        let files = StateRegistry::register_long(
            app,
            "git.changed-files",
            "The changed files of the Git repository, sorted by path: those from firstFile on out of fileCount, each with its section, the letter for what happened to it, the old path of a rename and the kind of a conflict. Parts with the same stateNumber belong together.",
            files_reader,
        );
        let dialog = service.downgrade();
        let identity_reader = Rc::new(move |reader_app: &App| dialog.upgrade().map_or(Value::Null, |upgraded| upgraded.read(reader_app).identity_state()));
        let identity = StateRegistry::register(
            app,
            "git.identity",
            "The dialog for the name and e-mail address of commits, or null while it is closed: the name and e-mail address typed, the scope they are stored in (all for every repository, repository for this one only), and whether Save and Commit can be pressed.",
            identity_reader,
        );
        let listed_repositories = service.downgrade();
        let repositories_reader = Rc::new(move |reader_app: &App| {
            listed_repositories
                .upgrade()
                .map_or_else(|| json!({ "repositories": [], "isPickerOpen": false }), |upgraded| upgraded.read(reader_app).repositories_json())
        });
        let repositories = StateRegistry::register(
            app,
            "git.repositories",
            "The repositories Rustide knows about, to switch between (GITBAR-013): the open solution's repository, when it is in one, and those of the solutions Rustide has seen, each once, with its name, the absolute path of its top folder and whether it is the one the Git parts show; and whether the repository picker is open.",
            repositories_reader,
        );
        let stashes_service = service.downgrade();
        let stashes_reader =
            Rc::new(move |reader_app: &App, part: StatePart| stashes_service.upgrade().map_or_default(|upgraded| upgraded.read(reader_app).stashes_json(part)));
        let stashes = StateRegistry::register_long(
            app,
            "git.stashes",
            "The stashes of the Git repository, newest first: those from firstStash on out of stashCount, each with its id, message, branch, date, place, the commit it is based on and the number of files it changes. In full it holds the selected stash and, when its details are open, the details of that stash. Parts with the same stateNumber belong together.",
            stashes_reader,
        );
        let commit_files_service = service.downgrade();
        let commit_files_reader = Rc::new(move |reader_app: &App, part: StatePart| {
            commit_files_service.upgrade().map_or_default(|upgraded| upgraded.read(reader_app).commit_files_json(part, reader_app))
        });
        let commit_files = StateRegistry::register_long(
            app,
            "git.commit-files",
            "The files of the selected commit or stash, those from firstFile on out of fileCount, each with its path, the letter for what happened to it and the old path of a rename, with the commit they belong to and whether they are being read. Parts with the same stateNumber belong together.",
            commit_files_reader,
        );
        let branches = service.downgrade();
        let branches_reader = Rc::new(move |reader_app: &App, part: StatePart| {
            branches.upgrade().map_or_else(
                || json!({ "branchCount": 0, "firstBranch": 0, "branches": [] }),
                |upgraded| upgraded.read(reader_app).branches_state(part, reader_app),
            )
        });
        let branches_state = StateRegistry::register_long(
            app,
            "git.branches",
            "The branches of the repository as they were last read: all local branches and then all remote ones, by name, whatever the filter; branchCount and firstBranch say how many there are and where the part begins. isReading says whether a read runs, and the picker fields say whether the branch picker is open, where, which tab it shows and what its filter box says.",
            branches_reader,
        );
        let branch_dialog = service.downgrade();
        let branch_dialog_reader =
            Rc::new(move |reader_app: &App| branch_dialog.upgrade().map_or(Value::Null, |upgraded| upgraded.read(reader_app).branch_dialog_state()));
        let branch_dialog_state = StateRegistry::register(
            app,
            "git.branch-dialog",
            "The New Branch or Rename Branch dialog, or null while none is open: the name typed, the base branch of the New Branch dialog, its check boxes, the list of base branches and whether Create or Rename can be pressed.",
            branch_dialog_reader,
        );
        let remotes_shown = service.downgrade();
        let remotes_reader = Rc::new(move |reader_app: &App| remotes_shown.upgrade().map_or(Value::Null, |upgraded| upgraded.read(reader_app).remotes_state()));
        let remotes = StateRegistry::register(
            app,
            "git.remotes",
            "The remotes of the Git repository, each with its name and the addresses for fetching and pushing without secrets, which remote Fetch and Push use, and whether the Manage Remotes dialog is open.",
            remotes_reader,
        );
        for id in
            [repository, files, identity, repositories, stashes, commit_files, branches_state, branch_dialog_state, remotes].into_iter().filter_map(Result::err)
        {
            tracing::warn!(id, "a state of Git is already registered");
        }
    }

    /// Registers what is finished before Rustide ends. It does not keep `service` alive before that.
    fn register_exit(service: &Entity<Self>, app: &mut App) {
        let exiting = service.downgrade();
        let finish = Rc::new(move |finish_app: &mut App| {
            let Some(finishing_service) = exiting.upgrade() else { return Task::ready(Ok(())) };
            let finished = finishing_service.update(finish_app, Self::finish_operations);
            // The windows that may hold the service last close now, so this does.
            finish_app.spawn(async move |task_app| {
                finished.await;
                let is_idle = task_app.read_entity(&finishing_service, |this, _| this.is_idle());
                if is_idle { Ok(()) } else { Err("an operation in the repository goes on by itself".to_owned()) }
            })
        });
        if let Err(error) = register_exit_work(app, ExitWork { name: "Git", limit: EXIT_PATIENCE, finish }) {
            tracing::warn!(%error, "Rustide does not wait for Git when it exits");
        }
    }

    /// Reads the repository because somebody has asked for it (GITBASE-014). A person goes on by that, and an agent needs Run Programs while Rustide waits
    /// (GITBASE-103).
    fn refresh_as_asked(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.folder.is_some() {
            match CommandDispatcher::origin(context) {
                CommandOrigin::User => {
                    self.end_waiting_for_person(context);
                    self.next_read = NextRead::OfPerson;
                }
                CommandOrigin::Agent(_) if self.waits_for_person => AgentPermissions::check_waiting(context, &[&RUN_PROGRAMS])?,
                CommandOrigin::Agent(_) | CommandOrigin::Rustide => {}
            }
        }
        self.refresh(context)
    }

    /// Takes in that a person goes on in the repository that is shown: what agents have written up to now no longer keeps Rustide from reading (GITBASE-103).
    fn end_waiting_for_person(&self, context: &Context<'_, Self>) {
        let top_folder = self.state.snapshot().map(|snapshot| snapshot.top_folder.clone());
        self.guard.go_on(self.read_folder().into_iter().chain(top_folder));
        let guard = Arc::clone(&self.guard);
        context.background_spawn(async move { guard.settle() }).detach();
    }

    /// Reads the repository at once, or as soon as the read that runs has ended (GITBASE-014).
    fn refresh(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.folder.is_none() {
            return Err("There is no repository to read while no solution is open.".to_owned());
        }
        if self.is_reading() {
            self.is_refresh_wanted = true;
        } else {
            self.start_read(context);
        }
        Ok(())
    }

    /// Reads the repository of `solution` when that is another one than before. A repository the user chose before belongs to the solution before, and is
    /// left for the new solution's own (GITBAR-013).
    fn follow_solution(&mut self, solution: &Entity<SolutionService>, context: &mut Context<'_, Self>) {
        let is_loading = solution.read(context).is_loading();
        let folder = solution.read(context).session().map(|session| session.solution().folder());
        if folder == self.folder.as_deref() {
            if folder.is_none() && !is_loading {
                self.drop_waiting_operations(None);
            }
            return;
        }
        self.folder = folder.map(Path::to_owned);
        self.chosen_repository = None;
        self.solution_repository = None;
        self.known_repositories.clear();
        self.leave_repository(context);
        self.close_operation(context);
        // Which operations that waited still belong to the new solution's repository is known once it has been read (GITBASE-015, GITBASE-030). Opening
        // a solution closes the one before it first, which drops nothing.
        if self.folder.is_none() && !is_loading {
            self.drop_waiting_operations(None);
        }
        // Until the first read says what else has to be followed, changes near the solution are not missed.
        self.follow_folders(self.folder.iter().cloned().collect());
        self.show(if self.folder.is_some() { RepositoryState::Reading } else { RepositoryState::NoSolution }, context);
        if self.folder.is_none() {
            self.take_over_operations(true, context);
        }
        self.start_repository_scan(context);
        self.start_read(context);
        context.notify();
    }

    /// Returns the folder whose repository is read: the chosen repository's top folder, or else the solution's folder (GITBAR-013).
    fn read_folder(&self) -> Option<PathBuf> {
        self.chosen_repository.clone().or_else(|| self.folder.clone())
    }

    /// Looks for the repositories Rustide knows about away from the user interface thread, and keeps what it finds when it arrives (GITBAR-013). A look that
    /// is under way is dropped, since the newer one knows everything it does.
    fn start_repository_scan(&mut self, context: &mut Context<'_, Self>) {
        let solution_folder = self.folder.clone();
        let recent_solutions = RecentSolutions::paths(context).to_vec();
        let chosen_repository = self.chosen_repository.clone();
        let scan =
            context.background_spawn(async move { scan_known_repositories(solution_folder.as_deref(), &recent_solutions, chosen_repository.as_deref()) });
        self.repository_scan = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let found = scan.await;
            let updated = service.update(task_context, |this, update_context| {
                this.solution_repository = found.solution_repository;
                this.known_repositories = found.repositories;
                update_context.notify();
            });
            if updated.is_err() {
                tracing::debug!("the repositories were found after the Git service was gone");
            }
        }));
    }

    /// Ends the read of the repository that was shown and clears what belongs to it, so that another one can be read and shown.
    fn leave_repository(&mut self, context: &mut Context<'_, Self>) {
        self.read = None;
        self.is_refresh_wanted = false;
        self.next_read = NextRead::OfRustide;
        self.stop_waiting(context);
        self.changes = None;
        self.pause = None;
        self.last_read = None;
        self.forget_repository(context);
    }

    /// Clears what belongs to the repository that was shown: the message bar, what was chosen and typed for it, every dialog and the question that is open.
    /// What these do is for that repository, and they never act in another one (GITBASE-043, GITBASE-104).
    fn forget_repository(&mut self, context: &mut Context<'_, Self>) {
        self.shown_top_folder = None;
        self.messages.leave();
        self.bar_message = None;
        self.conflict_baseline.clear();
        self.confirmed_marker_stages.clear();
        self.running_push_target = None;
        self.close_remotes_dialog(context);
        self.selected_rows = SelectedRows::default();
        self.amend = AmendState::default();
        self.running_changed_paths.clear();
        self.filter_text.clear();
        self.pending_rename = None;
        self.selected_stash = None;
        self.dropped_stash = None;
        self.pending_drop = None;
        self.pending_switch = None;
        self.refused_switch = None;
        self.viewed_stash = None;
        self.commit_files = CommitFilesState::default();
        self.commit_files_generation = self.commit_files_generation.saturating_add(1);
        self.no_branch_count = None;
        self.progress.read_is_long = false;
        self.progress.running_is_long = false;
        self.progress.running_is_named = false;
        self.read_progress = None;
        self.naming = None;
        self.bar_naming = None;
        self.restore_status_text(context);
        let was_picker_open = self.picker.is_open;
        self.picker = BranchPickerState::default();
        self.branch_read = None;
        self.branches.clear();
        self.pending_deleted_branch = None;
        self.pending_undo = None;
        self.known_history = None;
        if was_picker_open {
            refresh_main_window_overlays(context);
        }
        self.close_branch_dialog(context);
        if let Some(form) = self.identity.form.take() {
            form.close(context);
        }
        self.identity.retry = None;
        self.identity.refused_commit = None;
        self.identity.running_commit = None;
        if let Some(question) = self.question.take() {
            QuestionService::withdraw(context, question);
        }
    }

    /// Shows the repository with the top folder `top_folder`, which the user chose, and reads it anew: operations that waited for another repository are
    /// dropped, and the state is shown as being read until the answer is there (GITBAR-013, GITBASE-015).
    fn show_repository(&mut self, top_folder: &Path, context: &mut Context<'_, Self>) {
        self.leave_repository(context);
        self.drop_waiting_operations(Some(top_folder));
        if let Some(folder) = self.read_folder() {
            self.follow_folders(vec![folder]);
        }
        self.show(RepositoryState::Reading, context);
        self.start_read(context);
        context.notify();
    }

    /// Notes a change when one of `documents` was saved, so that it shows also where the operating system does not report it. Typing is no change on disk
    /// (GITBASE-012).
    fn follow_documents(&mut self, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) {
        let well = documents.read(context);
        let entries = well.documents();
        let unsaved = || entries.iter().filter(|entry| entry.is_dirty(context)).map(|entry| entry.path());
        if unsaved().eq(self.unsaved_documents.iter().map(PathBuf::as_path)) {
            return;
        }
        let saved: Vec<PathBuf> = self.unsaved_documents.iter().filter(|path| well.find(path).is_some_and(|entry| !entry.is_dirty(context))).cloned().collect();
        self.unsaved_documents = unsaved().map(Path::to_owned).collect();
        self.note_saved_conflicts(&saved);
        let is_only_ignored = self.state.snapshot().is_some_and(|snapshot| !saved.is_empty() && saved.iter().all(|path| snapshot.is_ignored(path)));
        if !saved.is_empty() && self.state.can_change() && !is_only_ignored {
            self.note_change(context);
        }
    }

    /// Notes that the files of `saved` documents that are in conflict were written, so that replacing one asks first even before the next read has
    /// taken over the new content (GITCONFLICT-022).
    fn note_saved_conflicts(&mut self, saved: &[PathBuf]) {
        let Some(snapshot) = self.state.snapshot() else { return };
        for path in saved {
            let Some(relative) = snapshot.document_path(path) else { continue };
            if snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == relative) {
                self.conflict_baseline.insert(relative, None);
            }
        }
    }

    /// Notes that something may have changed just now, to be read after a pause.
    fn note_change(&mut self, context: &mut Context<'_, Self>) {
        let now = context.background_executor().now();
        self.changes = Some(Changes { first: self.changes.map_or(now, |changes| changes.first), last: now });
        self.read_after_pause(context);
    }

    /// Reads the changes, if there are any, when they have paused and the last read is long enough ago. While a read runs, its end comes back here.
    fn read_after_pause(&mut self, context: &mut Context<'_, Self>) {
        let (Some(changes), None) = (self.changes, &self.read) else { return };
        let after_changes = (changes.last + PAUSE).min(changes.first + LONGEST_PAUSE);
        let due = self.last_read.map_or(after_changes, |(end, duration)| after_changes.max(end + duration));
        let executor = context.background_executor();
        let pause = executor.timer(due.saturating_duration_since(executor.now()));
        self.pause = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            pause.await;
            if service.update(task_context, Self::start_read).is_err() {
                tracing::debug!("the Git service was gone before it read the changes");
            }
        }));
    }

    /// Starts reading the repository of the open solution, or the repository the user chose (GITBAR-013), if any. All changes up to now are read with it.
    /// Unless a person has asked for it, what agents have written is looked up first, if there can be anything, and then Rustide may have to wait
    /// (GITBASE-103).
    fn start_read(&mut self, context: &mut Context<'_, Self>) {
        let wanted_folder = self.read_folder();
        self.guard.show(wanted_folder.as_deref());
        let Some(folder) = wanted_folder else {
            drop_in_background(self.untold_operations.take_ended(), context);
            return;
        };
        self.is_refresh_wanted = false;
        self.changes = None;
        self.pause = None;
        self.guard.set_may_run_programs(AgentPermissions::is_on(context, &RUN_PROGRAMS));
        if mem::take(&mut self.next_read) == NextRead::OfPerson || !self.guard.has_to_look() {
            self.read_now(&folder, context);
            return;
        }
        let (guard, looked_up_folder) = (Arc::clone(&self.guard), folder.clone());
        let look_up = context.background_spawn(async move { guard.look_up(&looked_up_folder) });
        self.read = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let looked_up = look_up.await;
            if service.update(task_context, |this, update_context| this.follow_look_up(looked_up, &folder, update_context)).is_err() {
                tracing::debug!("the Git service was gone before it knew whether it may read");
            }
        }));
        context.notify();
    }

    /// Reads the repository in `folder`, or waits for a person, as `looked_up` says.
    fn follow_look_up(&mut self, looked_up: LookedUp, folder: &Path, context: &mut Context<'_, Self>) {
        if mem::take(&mut self.next_read) == NextRead::OfPerson {
            self.is_refresh_wanted = false;
            self.read_now(folder, context);
            return;
        }
        match looked_up {
            // An agent has written something meanwhile, so the configuration counts now.
            LookedUp::NobodyWrote(mark) if self.guard.has_written_since(mark) => self.start_read(context),
            LookedUp::NobodyWrote(_) | LookedUp::MayRead => self.read_now(folder, context),
            LookedUp::Waits => self.wait_for_person(context),
        }
    }

    /// Leaves everything as it was read last, and says that Rustide waits for a person (GITBASE-103).
    fn wait_for_person(&mut self, context: &mut Context<'_, Self>) {
        self.read = None;
        self.waits_for_person = true;
        if matches!(*self.state, RepositoryState::Reading) {
            self.show(RepositoryState::NotRead, context);
        }
        // Nobody knows when their effect is read, and how they went is known.
        self.take_over_operations(true, context);
        self.start_next_operation(context);
        self.bar_message = Some(BarMessage::warning(WAITING_MESSAGE));
        StatusMessage::set(context, WAITING_MESSAGE);
        if self.is_refresh_wanted {
            self.start_read(context);
        } else {
            self.read_after_pause(context);
        }
        context.notify();
    }

    /// Takes back what [`Self::wait_for_person`] has said, because Rustide reads again or shows something else.
    fn stop_waiting(&mut self, context: &mut Context<'_, Self>) {
        if !mem::take(&mut self.waits_for_person) {
            return;
        }
        if self.bar_message.as_ref().is_some_and(|message| message.text() == WAITING_MESSAGE) {
            self.bar_message = None;
        }
        StatusMessage::take_back(context, WAITING_MESSAGE);
    }

    /// Starts reading the repository that `folder` is in.
    fn read_now(&mut self, folder: &Path, context: &mut Context<'_, Self>) {
        self.stop_waiting(context);
        if matches!(*self.state, RepositoryState::NotRead) {
            self.show(RepositoryState::Reading, context);
        }
        self.progress.read_is_long = false;
        self.operations.note_read();
        let progress_delay = context.background_executor().timer(READ_PROGRESS_DELAY);
        self.read_progress = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            progress_delay.await;
            if service
                .update(task_context, |this, update_context| {
                    if this.read.is_some() {
                        this.progress.read_is_long = true;
                        update_context.notify();
                    }
                })
                .is_err()
            {
                tracing::debug!("the Git service was gone before a read took long");
            }
        }));
        let running = self.reader.start_read(folder);
        let executor = context.background_executor().clone();
        let started = executor.now();
        let read_rename_epoch = self.rename_epoch;
        let read = context.background_spawn(end_read(running, Arc::clone(&self.state), Arc::clone(&self.reader), self.start_telling(context), executor));
        self.read = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let EndedRead { data_folders, mut state, no_branch, told } = read.await;
            let finished = service.update(task_context, |this, update_context| {
                if let Some(ToldFiles { numbers, paths }) = told {
                    if let Some(solution) = SolutionService::main(update_context) {
                        solution.update(update_context, |opened, solution_context| opened.follow_files(Arc::clone(&paths), solution_context));
                    }
                    drop_in_background(this.untold_operations.take_told(&numbers, &paths), update_context);
                }
                for data_folder in data_folders {
                    ClosedFolders::close(update_context, data_folder);
                }
                this.finish_read(state.take().flatten(), started, read_rename_epoch, no_branch, update_context);
            });
            if finished.is_err() {
                tracing::debug!("the repository was read after the Git service was gone");
            }
        }));
        context.notify();
    }

    /// Begins to find the files that the operations have changed that have ended since the last read, for the language host, if there is one (DIAG-016).
    fn start_telling(&self, context: &Context<'_, Self>) -> Option<ChangedFileTelling> {
        let ended = self.untold_operations.ended();
        if ended.is_empty() {
            return None;
        }
        let client = LanguageHost::client(context)?;
        Some(ChangedFileTelling::start(client, &self.reader, ended, context.background_executor()).guarded_by(Arc::clone(&self.guard)))
    }

    /// Takes over the result of the read that was started at `started`, when the last rename report had the epoch `read_rename_epoch`: `state`, or nothing
    /// when it is the same as before.
    fn finish_read(
        &mut self,
        state: Option<RepositoryState>,
        started: Instant,
        read_rename_epoch: u64,
        no_branch: CountedNoBranch,
        context: &mut Context<'_, Self>,
    ) {
        let now = context.background_executor().now();
        self.read = None;
        self.progress.read_is_long = false;
        self.read_progress = None;
        self.last_read = Some((now, now.saturating_duration_since(started)));
        if let Some(state) = state {
            self.show(state, context);
            self.follow_last_commit(context);
        }
        if no_branch.has_reading {
            self.no_branch_count = no_branch.count;
        }
        // The state can be the same although another version is staged.
        self.follow_index(context);
        self.refs_epoch = self.refs_epoch.saturating_add(1);
        self.take_over_operations(false, context);
        self.drop_foreign_waiting_operations();
        self.start_next_operation(context);
        self.show_message(context);
        self.update_rename_offer(read_rename_epoch, context);
        // Also when nothing has changed: a folder that was gone meanwhile has to be followed anew.
        if let Some(folders) = self.state.folders_to_follow() {
            self.follow_folders(folders);
        }
        if self.is_refresh_wanted {
            self.start_read(context);
        } else {
            self.read_after_pause(context);
        }
        self.reload_branches_after_change(context);
        context.notify();
    }

    /// Makes `state` the one that is shown, and gives it the next number. When it is of another repository than the last one, which a read can find around the
    /// same folder, what belongs to that one is cleared first (GITBASE-104).
    fn show(&mut self, state: RepositoryState, context: &mut Context<'_, Self>) {
        let top_folder = state.snapshot().map(|snapshot| snapshot.top_folder.clone());
        if self.shown_top_folder.is_some() && top_folder.is_some() && self.shown_top_folder != top_folder {
            self.forget_repository(context);
        }
        let replaced = mem::replace(&mut self.state, Arc::new(state));
        if top_folder.is_some() {
            self.shown_top_folder.clone_from(&top_folder);
        }
        self.operations.show_repository(top_folder.as_deref());
        if replaced.snapshot().map(|snapshot| &snapshot.top_folder) != top_folder.as_ref() {
            self.offer_actions_again(context);
        }
        self.update_conflict_baseline();
        self.state_number = self.state_number.saturating_add(1);
        drop_in_background(replaced, context);
    }

    /// Notes the content of the files in conflict for the state that is shown now, so that an edit after the conflict arose can be told
    /// (GITCONFLICT-022). Files that are no longer in conflict leave the note.
    fn update_conflict_baseline(&mut self) {
        let Some(snapshot) = self.state.snapshot() else {
            self.conflict_baseline.clear();
            return;
        };
        let unmerged: BTreeSet<RepositoryPath> =
            snapshot.files.iter().filter(|file| file.section == ChangeSection::Unmerged).map(|file| file.path.clone()).collect();
        self.conflict_baseline.retain(|path, _| unmerged.contains(path));
        for path in unmerged {
            self.conflict_baseline.entry(path.clone()).or_insert_with(|| snapshot.conflict_hashes.get(&path).copied());
        }
    }

    /// Returns whether the file `path` in conflict was edited since the conflict arose (GITCONFLICT-022).
    pub(crate) fn is_conflict_edited(&self, path: &RepositoryPath) -> bool {
        let Some(baseline) = self.conflict_baseline.get(path) else { return false };
        let current = self.state.snapshot().and_then(|snapshot| snapshot.conflict_hashes.get(path).copied());
        *baseline != current
    }

    /// Drops the operations that still wait for their turn and are not for the repository `top_folder`, or are all of them when it is `None`,
    /// because their solution was closed or another one was opened (GITBASE-015, GITBASE-030, GITBASE-033).
    fn drop_waiting_operations(&mut self, top_folder: Option<&Path>) {
        for number in self.operations.drop_waiting_except(top_folder) {
            self.operations.record(number, None, Some(STALE_OPERATION_PROBLEM.to_owned()));
            tracing::debug!(number, "an operation that waited was dropped with its solution");
        }
    }

    /// Drops the operations that wait for a repository other than the one that is shown now (GITBASE-015, GITBASE-030).
    fn drop_foreign_waiting_operations(&mut self) {
        let top_folder = self.state.snapshot().map(|snapshot| snapshot.top_folder.clone());
        self.drop_waiting_operations(top_folder.as_deref());
    }

    /// Puts the status bar back to the text it had before a long operation named itself there, when it still shows that name. What stands in front of
    /// the text stays as it is now (GITBASE-031).
    fn restore_status_text(&mut self, context: &mut Context<'_, Self>) {
        let Some(named) = self.status_texts.take() else { return };
        if StatusMessage::text(context) != named.shown_text || StatusMessage::command(context).is_some() {
            return;
        }
        StatusMessage::restore(context, named.before);
    }

    /// Returns the state `git.repository`.
    fn to_repository_json(&self) -> Value {
        let mut state = self.state.to_repository_json(self.state_number, self.is_reading());
        if let Some(fields) = state.as_object_mut() {
            fields.insert("runningOperation".to_owned(), self.operations.running_to_json());
            fields.insert("operations".to_owned(), self.operations.records_to_json());
            fields.insert("message".to_owned(), self.bar_message.as_ref().map_or(Value::Null, BarMessage::to_json));
            if self.waits_for_person {
                fields.insert("waitsForPerson".to_owned(), Value::from(true));
            }
        }
        state
    }

    /// Returns why the branch that `command` names in `arguments` cannot be used in `snapshot`, when it cannot (GITBRANCH-053, GITBRANCH-060,
    /// GITBRANCH-061, GITBRANCH-070). A branch known from the branch list is checked there, otherwise against the branch names that the snapshot
    /// holds; a branch that is only in a snapshot that does not list branches is left to Git for a rebase.
    fn check_branch_argument(&self, command: OperationCommand, snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<(), String> {
        let Some(branch) = arguments.get("branch").map(str::trim).filter(|branch| !branch.is_empty()) else { return Ok(()) };
        let exists = self.branch_exists(snapshot, branch);
        if command == OperationCommand::MergeBranch && exists != Some(true) {
            return Err(format!("There is no branch named {branch}."));
        }
        if command == OperationCommand::RebaseBranch && exists == Some(false) {
            return Err(format!("There is no branch named {branch}."));
        }
        Ok(())
    }

    /// Returns whether `branch` is a branch of the repository in `snapshot`, or `None` when the snapshot does not tell which branches exist or `branch` is the
    /// whole name of a tag, on which a branch can be rebased too (GITHISTORY-014).
    fn branch_exists(&self, snapshot: &RepositorySnapshot, branch: &str) -> Option<bool> {
        if snapshot.is_current_branch(branch) {
            return Some(true);
        }
        let listing = self.branches.listing();
        let is_unknown = listing.is_none() && snapshot.local_branch_names.is_empty() && snapshot.remote_branch_names.is_empty();
        if is_unknown || matches!(BranchReference::whole(branch), Some(BranchReference::Revision(_))) {
            return None;
        }
        Some(snapshot.named_branch(listing, branch).is_some())
    }

    /// Returns why `command` cannot run right now, if so. An operation that is in the way comes first, because it ends by itself.
    pub(crate) fn check_command(&self, command: OperationCommand, app: &App) -> Result<(), String> {
        self.command_problem(command, app).map_or(Ok(()), |problem| Err(problem.sentence().to_owned()))
    }

    /// Returns why `command` cannot run right now, if so. An operation that is in the way comes first, because it ends by itself.
    fn command_problem(&self, command: OperationCommand, app: &App) -> Option<OperationProblem> {
        if self.operation_runner.is_none() {
            return Some(OperationProblem::other("This Rustide can only read repositories."));
        }
        if let Err(problem) = self.operations.check_can_start(command.kind()) {
            return Some(OperationProblem::other(problem));
        }
        command.problem(
            &self.state,
            SettingsRegistry::get(app, &COMMIT_ALL_INCLUDES_NEW_FILES),
            self.is_amend_effective(),
            SettingsRegistry::get(app, &ALLOW_FORCE_PUSH),
        )
    }

    /// Returns why nobody can run `command` right now, if so. While Rustide waits, what was read last can be old, so what it says keeps no person from going on
    /// with an operation (GITBASE-103).
    fn check_can_run(&self, command: OperationCommand, app: &App) -> Result<(), String> {
        let is_for_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        if self.waits_for_person && !is_for_agent && self.operation_runner.is_some() {
            return self.operations.check_can_start(command.kind());
        }
        self.check_command(command, app)
    }

    /// Runs `command`, for which [`Self::check_can_run`] found nothing in the way, and returns the number of the operation, or `None` when there is a question
    /// to be answered first. When there is nothing to do for a person in what was read before Rustide began to wait, it reads instead (GITBASE-103).
    fn run_command(&mut self, command: OperationCommand, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        if self.waits_for_person && CommandDispatcher::origin(context) == CommandOrigin::User && self.check_command(command, context).is_err() {
            self.refresh_as_asked(context)?;
            return Err(READING_FIRST.to_owned());
        }
        let mut arguments = arguments.clone();
        if command == OperationCommand::StageRename
            && arguments.get("oldPath").is_none()
            && arguments.get("path").is_none()
            && let Some(pending) = &self.pending_rename
        {
            arguments = arguments.with("oldPath", pending.old.to_string_lossy().into_owned()).with("path", pending.new.to_string_lossy().into_owned());
        }
        let part = self.chosen_part(command, &arguments, context)?;
        let merge = Self::chosen_merge(command, context)?;
        let wanted = WantedOperation {
            command,
            arguments,
            part,
            merge,
            folder: self.folder.clone(),
            top_folder: self.state.usable_snapshot()?.top_folder.clone(),
            origin: CommandDispatcher::origin(context),
            message: None,
            from_dialog: false,
        };
        self.check_repository_of_tab(&wanted.arguments, context)?;
        self.start_or_ask(wanted, None, context)
    }

    /// Stages the lines of `part`, for whoever runs the command now. A document with unsaved changes is asked about first (GITLINK-046, GITBASE-050).
    ///
    /// # Errors
    ///
    /// Returns why nothing can be staged now.
    pub(crate) fn stage_lines(&mut self, part: IndexPart, context: &mut Context<'_, Self>) -> Result<(), String> {
        let command = OperationCommand::StageDifference;
        self.check_can_run(command, context)?;
        let wanted = WantedOperation {
            command,
            arguments: CommandArguments::default(),
            part: Some(Arc::new(part)),
            merge: None,
            folder: self.folder.clone(),
            top_folder: self.state.usable_snapshot()?.top_folder.clone(),
            origin: CommandDispatcher::origin(context),
            message: None,
            from_dialog: false,
        };
        self.start_or_ask(wanted, None, context).map(drop)
    }

    /// Returns the result of the merge editor in the active tab when `command` accepts it (MERGEEDITOR-060).
    fn chosen_merge(command: OperationCommand, context: &mut Context<'_, Self>) -> Result<Option<Arc<AcceptedMerge>>, String> {
        if command != OperationCommand::AcceptMerge {
            return Ok(None);
        }
        let tab = active_merge_tab(context).ok_or_else(|| NO_MERGE_EDITOR.to_owned())?;
        tab.update(context, |merging, tab_context| merging.begin_accept(MergeQuestion::Asks, tab_context)).map(Some)
    }

    /// Accepts `merge` for `origin`, whose editor has made it ready: saving or closing the tab does what the command does (MERGEEDITOR-062, MERGEEDITOR-064).
    ///
    /// # Errors
    ///
    /// Returns why it cannot be accepted now.
    pub(crate) fn accept_merge(&mut self, merge: Arc<AcceptedMerge>, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_run(OperationCommand::AcceptMerge, context)?;
        let top_folder = self.state.usable_snapshot()?.top_folder.clone();
        if top_folder != merge.top_folder {
            return Err(OTHER_REPOSITORY.to_owned());
        }
        let wanted = WantedOperation {
            command: OperationCommand::AcceptMerge,
            arguments: CommandArguments::default(),
            part: None,
            merge: Some(merge),
            folder: self.folder.clone(),
            top_folder,
            origin,
            message: None,
            from_dialog: false,
        };
        self.start_or_ask(wanted, None, context).map(|_| ())
    }

    /// Returns why the merge in the active tab cannot be accepted now, when `command` accepts it.
    fn check_merge_command(&self, command: OperationCommand, app: &App) -> Result<(), String> {
        if command != OperationCommand::AcceptMerge {
            return Ok(());
        }
        let tab = active_merge_tab(app).ok_or_else(|| NO_MERGE_EDITOR.to_owned())?;
        let merging = tab.read(app);
        merging.check_acceptable()?;
        let is_shown = self.state.snapshot().is_some_and(|snapshot| snapshot.top_folder == merging.top_folder());
        if is_shown { Ok(()) } else { Err(OTHER_REPOSITORY.to_owned()) }
    }

    /// Starts what `wanted` says and returns its number, unless documents it reads have unsaved changes: then it asks first whether to save them, and returns
    /// `None` (GITBASE-050). It does not ask when the user has chosen that they are saved without asking (GITBASE-053), or when `left_out` are the paths of
    /// exactly these documents, which the user has decided not to save. Before an operation that asks first, the question comes after these (GITBASE-060).
    ///
    /// For an agent it is looked up first where the paths lead that it names, in the background. The number is returned then too, whatever follows
    /// (GITBASE-085).
    pub(crate) fn start_or_ask(
        &mut self,
        wanted: WantedOperation,
        left_out: Option<&BTreeSet<PathBuf>>,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let (requested, places) = self.request(&wanted, context)?;
        if self.needs_look_up(&wanted, &places, context) {
            self.operations.check_look_ups(OperationKind::of(&requested.operation))?;
            return Ok(Some(self.begin_look_up(wanted, &requested.operation, places, AfterLookUp::Start { left_out: left_out.cloned() }, context)));
        }
        self.start_or_ask_as(None, wanted, requested, left_out, context)
    }

    /// Does what [`Self::start_or_ask`] says with `requested`, whose paths need no look-up any more, under `number` if the operation has one.
    fn start_or_ask_as(
        &mut self,
        number: Option<u64>,
        wanted: WantedOperation,
        mut requested: RequestedOperation,
        left_out: Option<&BTreeSet<PathBuf>>,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        if left_out.is_some_and(|paths| *paths == paths_of(&requested.documents)) {
            requested.documents.clear();
        }
        // The prompt of operations that can replace files comes always; the setting decides about the one for files they only read (GITBASE-053).
        let always_asks = matches!(
            requested.operation,
            GitOperation::UndoChanges { .. }
                | GitOperation::Ignore { .. }
                | GitOperation::ResolveConflict { .. }
                | GitOperation::ApplyStash { .. }
                | GitOperation::PopStash { .. }
                | GitOperation::Merge { .. }
                | GitOperation::Rebase { .. }
                | GitOperation::SwitchWithStash { .. }
                | GitOperation::CheckoutRemoteWithStash { .. }
                | GitOperation::CheckoutBranch { .. }
                | GitOperation::CheckoutRemoteBranch { .. }
                | GitOperation::CreateBranch { is_checked_out: true, .. }
        ) || requested.operation.changes_working_folder()
            || requested.operation.can_replace_files();
        if !requested.documents.is_empty() && (always_asks || SettingsRegistry::get(context, &ASK_BEFORE_USING_UNSAVED_FILES)) {
            self.ask(wanted, &requested.documents, context)?;
            return Ok(None);
        }
        self.confirm_or_start(number, wanted, requested, context)
    }

    /// Returns whether it has to be looked up on disk where `places` lead before what `wanted` says goes on: only for an agent, when its command or answer
    /// names paths, or when it comes after one whose paths are looked up, so that they stay in order (GITBASE-030, GITBASE-085). An answer to a
    /// person's question waits as well until it is known where the hooks lie, so that nothing is saved for one that is refused (GITBASE-101).
    fn needs_look_up(&self, wanted: &WantedOperation, places: &BTreeSet<PathBuf>, app: &App) -> bool {
        is_for_agent(wanted, app) && (!places.is_empty() || self.operations.is_looking_up() || needs_hooks_for_answer(wanted, app))
    }

    /// Looks up in the background where `places` lead for the agent that is responsible for `wanted`, which stands for `operation` now, and goes on with
    /// `after`. Returns the number of the operation.
    fn begin_look_up(
        &mut self,
        wanted: WantedOperation,
        operation: &GitOperation,
        places: BTreeSet<PathBuf>,
        after: AfterLookUp,
        context: &mut Context<'_, Self>,
    ) -> u64 {
        let number = self.operations.begin_look_up(OperationKind::of(operation), &wanted.top_folder);
        let (turn, is_over) = async_channel::bounded(1);
        let earlier = self.last_look_up.replace(is_over);
        self.look_up(LookUp { number, wanted, after, turn }, places, earlier, context);
        number
    }

    /// Finds out where `places` lead, waits until the look-up is over that `earlier` closes with, and hands `look_up` on. What follows is done on behalf of
    /// the agent, whose folders are those of now.
    fn look_up(&self, look_up: LookUp, places: BTreeSet<PathBuf>, earlier: Option<Receiver<()>>, context: &mut Context<'_, Self>) {
        let origin = responsible_origin(&look_up.wanted, context);
        // The hooks matter to an operation, whose turn comes later. Only an answer to a person's question must not be followed at all without them.
        let programs_of = if needs_hooks_for_answer(&look_up.wanted, context) { self.programs_to_look_up(&look_up.wanted.top_folder, context) } else { None };
        let found_out = AgentLookUp { access: FileAccess::of(context, origin), places, state: Arc::clone(&self.state), programs_of };
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (looked_up, refusal) = task_context
                    .background_spawn(async move {
                        let refusal = found_out.finish().err();
                        (found_out.places, refusal)
                    })
                    .await;
                if let Some(earlier) = earlier {
                    let _closed = earlier.recv().await;
                }
                let handed_on = task_context.update(|app| {
                    CommandDispatcher::run_for(app, origin, |agent_app| {
                        service.update(agent_app, |this, update_context| this.finish_look_up(look_up, &looked_up, refusal, update_context))
                    })
                });
                if handed_on.is_err() {
                    tracing::debug!("it was looked up where paths lead after the Git service was gone");
                }
            })
            .detach();
        context.notify();
    }

    /// Goes on with `look_up` when nothing speaks against `places`, and otherwise does nothing and tells `refusal` where the outcome of an operation is told
    /// (GITBASE-085). Everything may be different from when the look-up began.
    fn finish_look_up(&mut self, look_up: LookUp, places: &BTreeSet<PathBuf>, refusal: Option<String>, context: &mut Context<'_, Self>) {
        if refusal.is_none()
            && let Ok((_, places_now)) = self.request(&look_up.wanted, context)
            && !places_now.is_subset(places)
        {
            // The repository was read meanwhile, and there is more at the named place now.
            self.look_up(look_up, places_now, None, context);
            return;
        }
        // When MCP itself is off by now, that is the reason, and not a permission that is off with it (MCPOPTIONS-043).
        let refusal = AgentPermissions::check_going_on(context, &[]).err().or(refusal);
        let LookUp { number, wanted, after, turn } = look_up;
        self.operations.end_look_up(number);
        if !self.is_wanted_current(&wanted) {
            self.operations.record(number, None, Some(STALE_OPERATION_PROBLEM.to_owned()));
        } else if let Some(refusal) = refusal.or_else(|| self.check_after_look_up(&wanted, &after, context).err()) {
            let kind = wanted.command.kind();
            self.ask_again_after_refusal(wanted, after, context);
            self.conclude(Some(number), kind, Err(refusal), context);
        } else {
            self.go_on_with(Some(number), wanted, after, context);
        }
        drop(turn);
        self.release_waiters();
        context.notify();
    }

    /// Checks whether the agent that is responsible for `wanted` still may have what comes `after` its look-up: MCP and the permissions can have been switched
    /// off meanwhile (GITBASE-102).
    fn check_after_look_up(&self, wanted: &WantedOperation, after: &AfterLookUp, app: &App) -> Result<(), String> {
        match after {
            // Another question about the operation itself can follow, so only the answer counts here (GITBASE-084).
            AfterLookUp::Answer { answer, .. } => AgentPermissions::check_waiting(app, wanted.answer_needs(answer)),
            AfterLookUp::Start { .. } | AfterLookUp::Confirm(_) | AfterLookUp::LeaveCommits { .. } => self.check_agent(wanted.command, &wanted.arguments, app),
        }
    }

    /// Does what comes `after` the look-up for `wanted`, or after an answer for which nothing has to be looked up. What follows has the number `number` if
    /// there is one.
    pub(crate) fn go_on_with(&mut self, number: Option<u64>, wanted: WantedOperation, after: AfterLookUp, context: &mut Context<'_, Self>) {
        let kind = wanted.command.kind();
        let outcome = match after {
            AfterLookUp::Start { left_out } => {
                self.go_on_as(number, wanted, left_out.as_ref(), context);
                return;
            }
            AfterLookUp::Answer { asked, answer } => {
                self.carry_out_answer(number, wanted, &asked, answer, context);
                return;
            }
            AfterLookUp::Confirm(answered) => self.carry_out_confirmation(number, wanted, &answered, context),
            AfterLookUp::LeaveCommits { asked, saves_documents } => self.carry_out_leaving_commits(number, wanted, &asked, saves_documents, context),
        };
        self.conclude(number, kind, outcome, context);
    }

    /// Follows an answer to a question before what `wanted` says, as `after` has it, for an agent once it is known where the paths lead that the operation
    /// names (GITBASE-085).
    pub(crate) fn follow_answered(&mut self, wanted: WantedOperation, after: AfterLookUp, context: &mut Context<'_, Self>) {
        if is_for_agent(&wanted, context)
            && self.is_wanted_current(&wanted)
            && let Ok((requested, places)) = self.request(&wanted, context)
            && self.needs_look_up(&wanted, &places, context)
        {
            self.begin_look_up(wanted, &requested.operation, places, after, context);
            return;
        }
        self.go_on_with(None, wanted, after, context);
    }

    /// Asks a person's question again as it was when an agent's answer to it was refused after it had closed, so that the person can still answer it
    /// (GITBASE-085). A question that the agent caused is over.
    fn ask_again_after_refusal(&mut self, wanted: WantedOperation, after: AfterLookUp, context: &mut Context<'_, Self>) {
        if matches!(wanted.origin, CommandOrigin::Agent(_)) {
            return;
        }
        let asked_again = match after {
            AfterLookUp::Start { .. } => return,
            AfterLookUp::Answer { .. } => {
                let access = access_of_everybody(context);
                match self.request_with(&wanted, &access, context) {
                    Ok((requested, _)) if !requested.documents.is_empty() => self.ask(wanted, &requested.documents, context),
                    Ok(_) | Err(_) => return,
                }
            }
            AfterLookUp::Confirm(answered) => self.ask_confirmation(wanted, answered.asked, answered.saves_documents, context),
            AfterLookUp::LeaveCommits { asked, saves_documents } => self.ask_leaving_commits(wanted, asked, saves_documents, context),
        };
        if let Err(problem) = asked_again {
            tracing::debug!(%problem, "a question could not be asked again after an agent's answer to it was refused");
        }
    }

    /// Tells how it went to start the operation of `kind` when no command is there to say it: `outcome` as [`Self::start_or_ask`] returns it. An operation
    /// that has the number `number` already ends with it when it did not start, and the message bar says why, as for every one that failed.
    fn conclude(&mut self, number: Option<u64>, kind: OperationKind, outcome: Result<Option<u64>, String>, context: &mut Context<'_, Self>) {
        match (number, outcome) {
            (_, Ok(Some(_))) | (None, Ok(None)) => {}
            (Some(number), Ok(None)) => self.operations.record_asked(number),
            (None, Err(problem)) => StatusMessage::set(context, problem),
            (Some(number), Err(problem)) => {
                let message = BarMessage::failure(kind, &problem);
                self.operations.record(number, None, Some(message.text().to_owned()));
                self.bar_message = Some(message);
                StatusMessage::set(context, problem);
                context.notify();
            }
        }
    }

    /// Asks the question that comes before the operation of `requested`, if it asks first (GITBASE-060), and otherwise starts it, under `number` if it has one.
    fn confirm_or_start(
        &mut self,
        number: Option<u64>,
        wanted: WantedOperation,
        requested: RequestedOperation,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        if let GitOperation::ResetBranch { commit, .. } = &requested.operation {
            let (is_counted, counted, target, top_folder, head) = {
                let snapshot = self.state.usable_snapshot()?;
                let is_counted = self.reset_count_for(snapshot, commit).is_some();
                let counted = if is_counted { None } else { self.sync_reset_count(snapshot, commit) };
                (is_counted, counted, commit.clone(), snapshot.top_folder.clone(), snapshot.commit.clone().unwrap_or_default())
            };
            if !is_counted {
                let Some(count) = counted else {
                    return self.read_reset_count(wanted, target, context);
                };
                self.reset_count = Some(ResetCount { top_folder, head, commit: target, count });
            }
        }
        if let Some(facts) = self.leaving_commits_facts(&requested.operation) {
            let saves_documents = !requested.documents.is_empty();
            self.ask_leaving_commits(wanted, facts, saves_documents, context)?;
            return Ok(None);
        }
        if let Some(confirmation) = self.confirmation_of(&requested) {
            let saves_documents = !requested.documents.is_empty();
            self.ask_confirmation(wanted, confirmation, saves_documents, context)?;
            return Ok(None);
        }
        let started = self.operations.add_as(number, requested);
        self.start_next_operation(context);
        Ok(Some(started))
    }

    /// Returns the operation that `wanted` stands for in the repository as it is now, for a question that was answered (GITBASE-063).
    pub(crate) fn requested_now(&mut self, wanted: &WantedOperation, context: &mut Context<'_, Self>) -> Result<RequestedOperation, String> {
        self.check_command(wanted.command, context).and_then(|()| self.request(wanted, context)).map(|(requested, _)| requested)
    }

    /// Starts `requested`, whose question was answered and whose facts did not change (GITBASE-063), under `number` if it has one. Returns its number.
    pub(crate) fn start_requested(&mut self, number: Option<u64>, requested: RequestedOperation, context: &mut Context<'_, Self>) -> u64 {
        let started = self.operations.add_as(number, requested);
        self.start_next_operation(context);
        started
    }

    /// Returns the cached number of commits a reset to `commit` takes off the branch, when it was read for the branch's present head (GITHISTORY-061).
    fn reset_count_for(&self, snapshot: &RepositorySnapshot, commit: &str) -> Option<u64> {
        let head = snapshot.commit.as_deref()?;
        self.reset_count
            .as_ref()
            .filter(|count| count.top_folder == snapshot.top_folder && count.commit == commit && count.head == head)
            .map(|count| count.count)
    }

    /// Returns the number of commits a reset to `commit` takes off the branch, when the Git Repository window has read the history that tells it.
    fn sync_reset_count(&self, snapshot: &RepositorySnapshot, commit: &str) -> Option<u64> {
        let head = snapshot.commit.as_deref()?;
        self.with_known_history(|known| known?.count_between(snapshot, commit, head))
    }

    /// Reads in the background how many commits a reset to `commit` takes off the branch, and then asks the question before the reset (GITHISTORY-061).
    fn read_reset_count(&mut self, wanted: WantedOperation, commit: String, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let snapshot = self.state.usable_snapshot()?;
        let top_folder = snapshot.top_folder.clone();
        let head = snapshot.commit.clone().unwrap_or_default();
        let reader = Arc::clone(&self.reader);
        let background_folder = top_folder.clone();
        let background_commit = commit.clone();
        let background_head = head.clone();
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let counted =
                    task_context.background_spawn(async move { reader.count_commits_between(&background_folder, &background_commit, &background_head) }).await;
                let continued = service.update(task_context, |this, update_context| match counted {
                    Ok(count) => {
                        this.reset_count = Some(ResetCount { top_folder, head, commit, count });
                        this.continue_after_reset_count(wanted, update_context);
                    }
                    Err(problem) => StatusMessage::set(update_context, problem),
                });
                if continued.is_err() {
                    tracing::debug!("the Git service was gone before the reset question could be asked");
                }
            })
            .detach();
        Ok(None)
    }

    /// Asks the question before a reset, or starts it, once the number of commits it takes off the branch is known (GITHISTORY-061).
    fn continue_after_reset_count(&mut self, wanted: WantedOperation, context: &mut Context<'_, Self>) {
        if !self.is_wanted_current(&wanted) {
            return;
        }
        let mut requested = match self.requested_now(&wanted, context) {
            Ok(requested) => requested,
            Err(problem) => {
                StatusMessage::set(context, problem);
                return;
            }
        };
        requested.documents.clear();
        if let Err(problem) = self.confirm_or_start(None, wanted, requested, context) {
            StatusMessage::set(context, problem);
        }
    }

    /// Returns what the operation of `requested` asks about before it starts, or `None` when it starts at once (GITCHANGES-062, GITCHANGES-074,
    /// GITREMOTE-044, GITCONFLICT-022, GITCONFLICT-030, GITREMOTE-060, GITBRANCH-053).
    #[expect(clippy::too_many_lines, reason = "the question that each operation asks first is chosen in one place, which reads best in order")]
    fn confirmation_of(&self, requested: &RequestedOperation) -> Option<ConfirmationFacts> {
        let snapshot = self.state.snapshot()?;
        match &requested.operation {
            GitOperation::UndoChanges { restore, delete } => Some(ConfirmationFacts::Undo(UndoFacts::new(snapshot, restore.clone(), delete.clone()))),
            GitOperation::Amend { .. } if snapshot.is_last_commit_on_server() => Some(ConfirmationFacts::Amend(AmendFacts::of(snapshot))),
            GitOperation::CheckoutCommit { commit } => Some(ConfirmationFacts::CheckoutCommit { commit: commit.clone() }),
            GitOperation::RevertCommit { commit } => Some(ConfirmationFacts::RevertCommit { commit: commit.clone() }),
            GitOperation::ResetBranch { commit, mode } => Some(ConfirmationFacts::Reset(self.reset_facts(snapshot, commit, *mode))),
            GitOperation::CherryPickCommit { commit } => Some(ConfirmationFacts::CherryPickCommit { commit: commit.clone() }),
            GitOperation::SquashCommits { commits, message } => Some(ConfirmationFacts::Squash(SquashFacts {
                top_folder: snapshot.top_folder.clone(),
                commits: commits.clone(),
                message: message.clone(),
                on_server: snapshot.commit_counts.is_some_and(|counts| u64::try_from(commits.len()).unwrap_or(u64::MAX) > counts.outgoing),
            })),
            GitOperation::DeleteTag { tag } => Some(ConfirmationFacts::DeleteTag { tag: tag.clone() }),
            GitOperation::AmendMessage { commit, message } if snapshot.is_last_commit_on_server() => {
                Some(ConfirmationFacts::AmendMessage { commit: commit.clone(), message: message.clone() })
            }
            GitOperation::DropStash { stash } => Some(ConfirmationFacts::Drop(DropFacts { top_folder: snapshot.top_folder.clone(), stash: stash.clone() })),
            GitOperation::DropAllStashes => Some(ConfirmationFacts::DropAll(DropAllFacts {
                top_folder: snapshot.top_folder.clone(),
                stashes: snapshot.stashes.iter().map(|stash| stash.id.clone()).collect(),
            })),
            GitOperation::Merge { branch, .. } => BranchQuestionFacts::of(snapshot, branch).map(ConfirmationFacts::Merge),
            GitOperation::Rebase { branch } => BranchQuestionFacts::of(snapshot, branch).map(ConfirmationFacts::Rebase),
            GitOperation::DeleteBranch { branch, .. } => DeleteFacts::of(snapshot, self.branches.listing(), branch).ok().map(ConfirmationFacts::Delete),
            GitOperation::ForcePush { remote, branch } => Some(ConfirmationFacts::ForcePush(ForcePushFacts::new(snapshot, remote, branch))),
            GitOperation::AbortOperation { operation } => Some(ConfirmationFacts::Abort(AbortFacts::new(snapshot, *operation))),
            GitOperation::ResolveConflict { path, side } if self.is_conflict_edited(path) => {
                Some(ConfirmationFacts::ReplaceFile(ReplaceFileFacts::new(snapshot, path.clone(), *side)))
            }
            GitOperation::RemoveRemote { name } => {
                snapshot.remote(name).cloned().map(|remote| ConfirmationFacts::RemoveRemote(RemoveRemoteFacts::new(snapshot, remote)))
            }
            GitOperation::DeleteRemoteBranch { remote, branch } => {
                Some(ConfirmationFacts::DeleteRemoteBranch(DeleteRemoteBranchFacts::new(snapshot, remote, branch)))
            }
            GitOperation::Stage { paths } => StageMarkersFacts::of(snapshot, paths).map(ConfirmationFacts::StageMarkers),
            GitOperation::AcceptMerge { merge } if merge.asks && merge.open_conflicts > 0 => Some(ConfirmationFacts::AcceptMerge(AcceptMergeFacts::of(merge))),
            GitOperation::ResolveConflict { .. }
            | GitOperation::AcceptMerge { .. }
            | GitOperation::Unstage { .. }
            | GitOperation::StagePart { .. }
            | GitOperation::UnstagePart { .. }
            | GitOperation::Commit { .. }
            | GitOperation::SetIdentity { .. }
            | GitOperation::Ignore { .. }
            | GitOperation::DeleteFile { .. }
            | GitOperation::Amend { .. }
            | GitOperation::Stash { .. }
            | GitOperation::ApplyStash { .. }
            | GitOperation::PopStash { .. }
            | GitOperation::RestoreStash { .. }
            | GitOperation::SwitchWithStash { .. }
            | GitOperation::CheckoutRemoteWithStash { .. }
            | GitOperation::CheckoutBranch { .. }
            | GitOperation::CheckoutRemoteBranch { .. }
            | GitOperation::CreateBranch { .. }
            | GitOperation::RenameBranch { .. }
            | GitOperation::RestoreBranch { .. }
            | GitOperation::Fetch { .. }
            | GitOperation::Pull { .. }
            | GitOperation::Push { .. }
            | GitOperation::PushTags { .. }
            | GitOperation::Sync { .. }
            | GitOperation::CommitAndPush { .. }
            | GitOperation::CommitAndSync { .. }
            | GitOperation::ContinueOperation { .. }
            | GitOperation::SkipCommit { .. }
            | GitOperation::AddRemote { .. }
            | GitOperation::EditRemote { .. }
            | GitOperation::NewTag { .. }
            | GitOperation::PushTag { .. }
            | GitOperation::UnsetUpstream { .. }
            | GitOperation::AmendMessage { .. }
            | GitOperation::UndoBranchChange { .. } => None,
        }
    }

    /// Returns the facts that the question before a reset names (GITHISTORY-061).
    fn reset_facts(&self, snapshot: &RepositorySnapshot, commit: &str, mode: ResetMode) -> ResetFacts {
        let count = self.reset_count_for(snapshot, commit).unwrap_or(0);
        let mut changed_paths: Vec<&RepositoryPath> =
            snapshot.files.iter().filter(|file| !(file.section == ChangeSection::Changes && file.kind == ChangeKind::Added)).map(|file| &file.path).collect();
        changed_paths.sort_unstable();
        changed_paths.dedup();
        let on_server = count > 0 && snapshot.commit_counts.is_some_and(|counts| count > counts.outgoing);
        ResetFacts {
            top_folder: snapshot.top_folder.clone(),
            branch: snapshot.branch.clone(),
            head: snapshot.commit.clone(),
            commit: commit.to_owned(),
            mode,
            count,
            changed_files: u64::try_from(changed_paths.len()).unwrap_or(u64::MAX),
            on_server,
        }
    }

    /// Returns the question before the operation of `confirmation`, as the snapshot shows it now.
    fn confirmation_question(snapshot: &RepositorySnapshot, confirmation: &ConfirmationFacts, origin: CommandOrigin) -> Question {
        match confirmation {
            ConfirmationFacts::Undo(facts) => undo_question(snapshot, facts, origin),
            ConfirmationFacts::Amend(_) | ConfirmationFacts::AmendMessage { .. } => amend_question(snapshot, origin),
            ConfirmationFacts::CheckoutCommit { commit } => checkout_commit_question(commit, origin),
            ConfirmationFacts::RevertCommit { commit } => revert_commit_question(commit, None, origin),
            ConfirmationFacts::Reset(facts) => reset_question(snapshot, facts, origin),
            ConfirmationFacts::CherryPickCommit { commit } => cherry_pick_question(commit, None, origin),
            ConfirmationFacts::Squash(facts) => squash_question(snapshot, facts, origin),
            ConfirmationFacts::DeleteTag { tag } => delete_tag_question(tag, origin),
            ConfirmationFacts::Drop(facts) => drop_question(snapshot, facts, origin),
            ConfirmationFacts::DropAll(facts) => drop_all_question(snapshot, facts, origin),
            ConfirmationFacts::Merge(facts) => merge_question(facts, origin),
            ConfirmationFacts::Rebase(facts) => rebase_question(snapshot, facts, origin),
            ConfirmationFacts::Delete(facts) => delete_question(facts, origin),
            ConfirmationFacts::ForcePush(facts) => force_push_question(facts, origin),
            ConfirmationFacts::Abort(facts) => abort_question(facts, origin),
            ConfirmationFacts::ReplaceFile(facts) => replace_file_question(snapshot, facts, origin),
            ConfirmationFacts::RemoveRemote(facts) => remove_remote_question(facts, origin),
            ConfirmationFacts::DeleteRemoteBranch(facts) => delete_remote_branch_question(facts, origin),
            ConfirmationFacts::StageMarkers(facts) => stage_markers_question(facts, origin),
            ConfirmationFacts::AcceptMerge(facts) => accept_merge_question(facts, origin),
        }
    }

    /// Asks `confirmation` before what `wanted` says starts. `saves_documents` says whether documents with unsaved changes are saved without asking before
    /// the operation, because the setting says so (GITBASE-053); otherwise the documents were already dealt with.
    fn ask_confirmation(
        &mut self,
        wanted: WantedOperation,
        confirmation: ConfirmationFacts,
        saves_documents: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let question = {
            let snapshot = self.state.usable_snapshot()?;
            Self::confirmation_question(snapshot, &confirmation, wanted.origin)
        };
        let service = context.weak_entity();
        let check = Self::answer_check(&wanted, move |_| saves_documents, context);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            let answered = AnsweredConfirmation { asked: confirmation, saves_documents, answer };
            if service.update(answer_app, |this, update_context| this.follow_confirmation(wanted, answered, update_context)).is_err() {
                tracing::debug!("a question was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Returns what a question before what `wanted` says asks about each answer before it closes ([`QuestionService::ask_with_check`]). `saves_documents` says
    /// of an answer whether documents are saved after it.
    pub(crate) fn answer_check<SavesDocuments: Fn(&'static str) -> bool + 'static>(
        wanted: &WantedOperation,
        saves_documents: SavesDocuments,
        context: &Context<'_, Self>,
    ) -> impl Fn(&'static str, &mut App) -> Result<(), String> + 'static + use<SavesDocuments> {
        let service = context.weak_entity();
        let wanted = wanted.clone();
        move |answer: &'static str, check_app: &mut App| {
            // Without the service there is nothing to refuse: following the answer does nothing then.
            service.update(check_app, |this, update_context| this.check_answer(&wanted, saves_documents(answer), update_context)).unwrap_or(Ok(()))
        }
    }

    /// Checks whether the one who is responsible for an answer to a question before what `wanted` says may have it: an agent's answer is checked as its own
    /// command would be, and with `saves_documents` also the documents that would be saved (GITBASE-085). When what the question says is no longer true, that
    /// is not refused here, because the question comes again with the new facts then (GITBASE-063).
    fn check_answer(&mut self, wanted: &WantedOperation, saves_documents: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let origin = responsible_origin(wanted, context);
        if !matches!(origin, CommandOrigin::Agent(_)) || !self.is_wanted_current(wanted) {
            return Ok(());
        }
        let everybody = access_of_everybody(context);
        // A check changes nothing, so what the message bar says about a commit without a message has to wait until the answer is followed.
        let bar_message = self.bar_message.clone();
        let for_everybody = self.request_with(wanted, &everybody, context);
        self.bar_message = bar_message;
        let Ok((requested, _)) = for_everybody else { return Ok(()) };
        self.request(wanted, context)?;
        if !saves_documents {
            return Ok(());
        }
        CommandDispatcher::run_for(context, origin, |agent_app| requested.documents.iter().try_for_each(|entry| entry.check_access(agent_app)))
    }

    /// Follows the answer to a question before an operation, for an agent once it is known where the paths lead that the operation names (GITBASE-085).
    fn follow_confirmation(&mut self, wanted: WantedOperation, answered: AnsweredConfirmation, context: &mut Context<'_, Self>) {
        self.question = None;
        if answered.answer == CANCEL_ANSWER || answered.answer == BRANCH_CANCEL_ANSWER {
            return;
        }
        let is_same_repository = self.state.usable_snapshot().is_ok_and(|snapshot| wanted.is_for(self.folder.as_deref(), &snapshot.top_folder));
        if !is_same_repository {
            StatusMessage::set(context, "Nothing was done, because another solution or repository was opened meanwhile.");
            return;
        }
        self.follow_answered(wanted, AfterLookUp::Confirm(answered), context);
    }

    /// Carries out the answer to a question before an operation, which starts under `number` if it has one: what the question named is checked again, and when
    /// that has changed nothing happens and the question is shown again with the new facts (GITBASE-063). Returns what [`Self::start_or_ask`] does.
    fn carry_out_confirmation(
        &mut self,
        number: Option<u64>,
        wanted: WantedOperation,
        answered: &AnsweredConfirmation,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let AnsweredConfirmation { asked, saves_documents, answer } = answered;
        let saves_documents = *saves_documents;
        let mut requested = self.requested_now(&wanted, context)?;
        if !saves_documents {
            requested.documents.clear();
        }
        let Some(current) = self.confirmation_of(&requested) else {
            if matches!(requested.operation, GitOperation::DeleteBranch { .. }) {
                return Err("Nothing was done, because the branch is no longer there to delete.".to_owned());
            }
            // The question no longer applies, as the commit is no longer amended or is no longer on the server: what was asked for goes on.
            let started = self.operations.add_as(number, requested);
            self.start_next_operation(context);
            return Ok(Some(started));
        };
        let is_an_answer = asked.is_same_kind(&current)
            && *answer == current.action_answer()
            && match (asked, &current) {
                (ConfirmationFacts::Reset(asked_facts), ConfirmationFacts::Reset(current_facts)) => asked_facts.mode == current_facts.mode,
                _ => true,
            };
        if !is_an_answer {
            let problem = "Nothing was done, because the question no longer fits what would be done.";
            return number.map_or(Ok(None), |_| Err(problem.to_owned()));
        }
        let is_same = match (asked, &current) {
            (ConfirmationFacts::Reset(asked_facts), ConfirmationFacts::Reset(current_facts)) => {
                asked_facts.top_folder == current_facts.top_folder
                    && asked_facts.commit == current_facts.commit
                    && asked_facts.branch == current_facts.branch
                    && asked_facts.head == current_facts.head
                    && asked_facts.mode == current_facts.mode
                    && asked_facts.changed_files == current_facts.changed_files
                    && asked_facts.on_server == current_facts.on_server
                    && asked_facts.count == current_facts.count
            }
            _ => *asked == current,
        };
        if is_same {
            let is_confirmed_stage = matches!(asked, ConfirmationFacts::StageMarkers(_));
            let started = self.operations.add_as(number, requested);
            if is_confirmed_stage {
                self.confirmed_marker_stages.insert(started);
            }
            self.start_next_operation(context);
            Ok(Some(started))
        } else {
            let pending_count = if let ConfirmationFacts::Reset(current_facts) = &current
                && self.state.usable_snapshot().is_ok_and(|snapshot| self.reset_count_for(snapshot, &current_facts.commit).is_none())
            {
                Some(current_facts.commit.clone())
            } else {
                None
            };
            if let Some(commit) = pending_count {
                self.reset_count = None;
                self.read_reset_count(wanted, commit, context)
            } else {
                self.ask_confirmation(wanted, current, saves_documents, context).map(|()| None)
            }
        }
    }

    /// Returns the operation that `wanted` stands for in the repository as it is now, with the documents that have to be saved first, and for an agent the
    /// paths that have to be looked up on disk before it starts. The paths it names have to be such that whoever is responsible may name them
    /// ([`responsible_origin`], GITBASE-085).
    fn request(&mut self, wanted: &WantedOperation, context: &mut Context<'_, Self>) -> Result<(RequestedOperation, BTreeSet<PathBuf>), String> {
        let origin = responsible_origin(wanted, context);
        let access = CommandDispatcher::run_for(context, origin, |origin_app| FileAccess::now(origin_app));
        self.request_with(wanted, &access, context)
    }

    /// Returns what [`Self::request`] does for somebody who may use the files that `access` says.
    #[expect(clippy::too_many_lines, reason = "the operation is built from all its arguments and checked in one place, which reads best in order")]
    fn request_with(
        &mut self,
        wanted: &WantedOperation,
        access: &FileAccess,
        context: &mut Context<'_, Self>,
    ) -> Result<(RequestedOperation, BTreeSet<PathBuf>), String> {
        let state = Arc::clone(&self.state);
        let snapshot = state.usable_snapshot()?;
        let is_commit = matches!(wanted.command.kind(), OperationKind::Commit | OperationKind::CommitAndPush | OperationKind::CommitAndSync);
        let is_stash = matches!(wanted.command, OperationCommand::StashAll | OperationCommand::StashAllKeepStaged);
        let message = wanted.message.clone().unwrap_or_else(|| committed_text(self.messages.text()));
        if is_commit && message.is_empty() {
            let problem = "Type a message for the commit first.";
            self.bar_message = Some(BarMessage::information(problem));
            context.notify();
            return Err(problem.to_owned());
        }
        let includes_new_files = SettingsRegistry::get(context, &COMMIT_ALL_INCLUDES_NEW_FILES);
        let is_amend_ticked = self.is_amend_effective();
        let box_text = self.messages.text().to_owned();
        let stash_message = committed_text(&box_text);
        let prepared = self.prepare_history_command(wanted.command, &wanted.arguments, snapshot)?;
        let arguments = prepared.as_ref().unwrap_or(&wanted.arguments);
        let places = NamedPlaces::new(snapshot, access);
        let mut operation = wanted.command.operation(
            snapshot,
            arguments,
            OperationContext {
                message,
                includes_new_files,
                selected: &self.selected_rows,
                filter: &self.filter_text,
                is_amend_ticked,
                stash_message: stash_message.clone(),
                selected_stash: self.selected_stash.clone(),
                dropped_stash: self
                    .dropped_stash
                    .as_ref()
                    .filter(|dropped| dropped.top_folder == snapshot.top_folder)
                    .map(|dropped| (dropped.stash.id.clone(), dropped.stash.subject.clone())),
                commits_after_merge: SettingsRegistry::get(context, &COMMIT_CHANGES_AFTER_MERGE),
                places: &places,
                part: wanted.part.clone(),
                merge: wanted.merge.clone(),
            },
        )?;
        self.check_branch_argument(wanted.command, snapshot, &wanted.arguments)?;
        if let GitOperation::DeleteBranch { branch, commit } = &mut operation
            && let Ok(facts) = DeleteFacts::of(snapshot, self.branches.listing(), branch)
        {
            *commit = facts.commit;
        }
        let typed_message = if is_commit {
            let typed = self.messages.text();
            Some(match &wanted.message {
                Some(retried) if committed_text(typed) != *retried => retried.clone(),
                Some(_) | None => typed.to_owned(),
            })
        } else if is_stash && wanted.arguments.get("message").is_none() && !stash_message.is_empty() {
            Some(box_text)
        } else {
            None
        };
        let undo_commit = matches!(operation, GitOperation::ResetBranch { .. } | GitOperation::SquashCommits { .. } | GitOperation::AmendMessage { .. })
            .then(|| snapshot.commit.clone())
            .flatten();
        let success_message = success_message_of(&operation, snapshot);
        let branch_outcome = RequestedOperation::branch_outcome_of(&operation);
        let places = places.into_allowed();
        let claim = is_for_agent(wanted, context).then(|| AgentClaim {
            origin: responsible_origin(wanted, context),
            command: wanted.command,
            arguments: wanted.arguments.clone(),
            folder: wanted.folder.clone(),
            places: places.clone(),
        });
        let requested = RequestedOperation {
            documents: self.unsaved_documents_for(&operation, snapshot, context),
            operation,
            top_folder: snapshot.top_folder.clone(),
            origin: wanted.origin,
            typed_message,
            is_finishing: wanted.command.kind() == OperationKind::Commit && snapshot.ongoing_operation.is_some(),
            success_message,
            is_from_dialog: wanted.from_dialog,
            branch_outcome,
            undo_commit,
            claim,
        };
        Ok((requested, places))
    }

    /// Notes what the Git Repository window has read of the references and history, for checks of a commit before it asks
    /// (GITHISTORY-061, GITHISTORY-062).
    pub(crate) fn set_known_history(&mut self, known: Option<KnownHistory>) {
        self.known_history = known;
    }

    /// Returns what the window has read of the history and references, for `read` (GITHISTORY-061, GITHISTORY-062).
    fn with_known_history<Output>(&self, read: impl FnOnce(Option<&KnownHistory>) -> Output) -> Output {
        read(self.known_history.as_ref())
    }

    /// Resolves `revision` against the references and history that the window has read or the branch list (GITHISTORY-061, GITHISTORY-062).
    fn resolve_commit(&self, known: Option<&KnownHistory>, snapshot: &RepositorySnapshot, revision: &str) -> Option<String> {
        if let Some(known) = known
            && let Some(resolved) = known.resolve(snapshot, revision)
        {
            return Some(resolved);
        }
        let revision = revision.trim();
        if revision == "HEAD" || snapshot.is_current_branch(revision) || snapshot.commit.as_deref() == Some(revision) {
            return snapshot.commit.clone();
        }
        self.branches.listing().and_then(|listing| listing.named(revision)).map(|branch| branch.commit_id.clone())
    }

    /// Returns the arguments of a history command with its commit names resolved, after checking what the loaded history tells
    /// (GITHISTORY-051, GITHISTORY-060 to GITHISTORY-063).
    #[expect(clippy::too_many_lines, reason = "the checks of every history command are read together, one after the other")]
    fn prepare_history_command(
        &self,
        command: OperationCommand,
        arguments: &CommandArguments,
        snapshot: &RepositorySnapshot,
    ) -> Result<Option<CommandArguments>, String> {
        match command {
            OperationCommand::ResetBranch => self.prepare_reset_arguments(arguments, snapshot),
            OperationCommand::CherryPickCommit => self.prepare_cherry_pick_arguments(arguments, snapshot),
            OperationCommand::AmendMessage => self.prepare_amend_arguments(arguments, snapshot),
            OperationCommand::SquashCommits => self.prepare_squash_arguments(arguments, snapshot),
            OperationCommand::UndoBranchChange => {
                self.check_undo_offer(arguments, snapshot)?;
                Ok(None)
            }
            OperationCommand::Stage
            | OperationCommand::StageAll
            | OperationCommand::Unstage
            | OperationCommand::UnstageAll
            | OperationCommand::StageDifference
            | OperationCommand::UnstageDifference
            | OperationCommand::CommitAll
            | OperationCommand::CommitStaged
            | OperationCommand::SetIdentity
            | OperationCommand::UndoChanges
            | OperationCommand::IgnoreAndUntrack
            | OperationCommand::IgnoreFile
            | OperationCommand::IgnoreExtension
            | OperationCommand::DeleteChangedFile
            | OperationCommand::StageRename
            | OperationCommand::Fetch
            | OperationCommand::Pull
            | OperationCommand::Push
            | OperationCommand::PushTags
            | OperationCommand::Sync
            | OperationCommand::ForcePush
            | OperationCommand::CommitAndPush
            | OperationCommand::CommitAndSync
            | OperationCommand::AbortOperation
            | OperationCommand::ContinueOperation
            | OperationCommand::SkipCommit
            | OperationCommand::KeepCurrent
            | OperationCommand::TakeIncoming
            | OperationCommand::AcceptMerge
            | OperationCommand::AddRemote
            | OperationCommand::EditRemote
            | OperationCommand::RemoveRemote
            | OperationCommand::DeleteRemoteBranch
            | OperationCommand::StashAll
            | OperationCommand::StashAllKeepStaged
            | OperationCommand::ApplyStash
            | OperationCommand::PopStash
            | OperationCommand::DropStash
            | OperationCommand::DropAllStashes
            | OperationCommand::RestoreDroppedStash
            | OperationCommand::MergeBranch
            | OperationCommand::RebaseBranch
            | OperationCommand::CheckoutBranch
            | OperationCommand::CheckoutRemoteBranch
            | OperationCommand::NewBranch
            | OperationCommand::RenameBranch
            | OperationCommand::DeleteBranch
            | OperationCommand::RestoreBranch
            | OperationCommand::CheckoutCommit
            | OperationCommand::RevertCommit
            | OperationCommand::NewTag
            | OperationCommand::DeleteTag
            | OperationCommand::PushTag
            | OperationCommand::UnsetUpstream => Ok(None),
        }
    }

    /// Returns the arguments of `git.reset-branch` with the commit resolved, refusing a commit id that does not exist when the loaded history is complete
    /// (GITHISTORY-061).
    fn prepare_reset_arguments(&self, arguments: &CommandArguments, snapshot: &RepositorySnapshot) -> Result<Option<CommandArguments>, String> {
        let Some(commit) = argument_value(arguments, "commit") else { return Ok(None) };
        let resolved = self.with_known_history(|known| {
            if let Some(resolved) = self.resolve_commit(known, snapshot, commit) {
                return Ok(Some(resolved));
            }
            if looks_like_commit_id(commit) && known.is_some_and(|known| known.is_complete_for(snapshot)) {
                return Err(format!("There is no commit {commit}."));
            }
            Ok(None)
        })?;
        Ok(resolved.filter(|resolved| resolved != commit).map(|resolved| replacing_argument(arguments, "commit", &resolved)))
    }

    /// Returns the arguments of `git.cherry-pick-commit` with the commit resolved, refusing the newest commit of the branch (GITHISTORY-060).
    fn prepare_cherry_pick_arguments(&self, arguments: &CommandArguments, snapshot: &RepositorySnapshot) -> Result<Option<CommandArguments>, String> {
        let Some(commit) = argument_value(arguments, "commit") else { return Ok(None) };
        let Some(resolved) = self.with_known_history(|known| self.resolve_commit(known, snapshot, commit)) else { return Ok(None) };
        if snapshot.commit.as_deref() == Some(resolved.as_str()) {
            return Err("The newest commit of the branch cannot be cherry-picked onto itself.".to_owned());
        }
        Ok((resolved != commit).then(|| replacing_argument(arguments, "commit", &resolved)))
    }

    /// Returns the arguments of `git.amend-commit-message` with the commit resolved, refusing a commit that is not the newest (GITHISTORY-051).
    fn prepare_amend_arguments(&self, arguments: &CommandArguments, snapshot: &RepositorySnapshot) -> Result<Option<CommandArguments>, String> {
        let Some(commit) = argument_value(arguments, "commit") else { return Ok(None) };
        let Some(resolved) = self.with_known_history(|known| self.resolve_commit(known, snapshot, commit)) else {
            if is_newest_commit(snapshot, commit) {
                return Ok(None);
            }
            return Err("Only the newest commit of the branch can be amended here.".to_owned());
        };
        if snapshot.commit.as_deref() != Some(resolved.as_str()) {
            return Err("Only the newest commit of the branch can be amended here.".to_owned());
        }
        Ok((resolved != commit).then(|| replacing_argument(arguments, "commit", &resolved)))
    }

    /// Returns the arguments of `git.squash-commits` with the commits resolved, refusing commits that do not end at the newest or do not follow each other
    /// when the loaded history tells it (GITHISTORY-062).
    fn prepare_squash_arguments(&self, arguments: &CommandArguments, snapshot: &RepositorySnapshot) -> Result<Option<CommandArguments>, String> {
        let Some(text) = argument_value(arguments, "commits") else { return Ok(None) };
        let requested: Vec<String> = text.split([',', ' ', '\t', '\n', '\r']).map(str::trim).filter(|part| !part.is_empty()).map(str::to_owned).collect();
        if requested.is_empty() {
            return Ok(None);
        }
        self.with_known_history(|known| {
            let mut resolved: Vec<String> = Vec::with_capacity(requested.len());
            for part in &requested {
                let Some(full) = self.resolve_commit(known, snapshot, part) else {
                    if looks_like_commit_id(part) && known.is_some_and(|known| known.is_complete_for(snapshot)) {
                        return Err(format!("There is no commit {part}."));
                    }
                    return Ok(None);
                };
                if !resolved.contains(&full) {
                    resolved.push(full);
                }
            }
            if let Some(known) = known
                && let Some(problem) = known.squash_problem(snapshot, &resolved)
            {
                return Err(problem);
            }
            let joined = resolved.join(",");
            Ok((joined != text).then(|| replacing_argument(arguments, "commits", &joined)))
        })
    }

    /// Checks that the branch change that the message bar offered Undo for is still the one `arguments` names (GITHISTORY-063, GITBASE-063).
    fn check_undo_offer(&self, arguments: &CommandArguments, snapshot: &RepositorySnapshot) -> Result<(), String> {
        let Some(pending) = self.pending_undo.as_ref() else { return Err("No branch change can be undone.".to_owned()) };
        let Some(commit) = argument_value(arguments, "commit") else { return Err("The commit is missing.".to_owned()) };
        let is_same = pending.top_folder == snapshot.top_folder
            && pending.branch == snapshot.branch
            && snapshot.commit.as_deref() == Some(pending.head.as_str())
            && is_commit_id_or_prefix(&pending.commit, commit);
        if is_same { Ok(()) } else { Err("Nothing was done, because the branch or repository changed since Undo was offered.".to_owned()) }
    }

    /// Asks whether `unsaved` are saved before what `wanted` says starts.
    fn ask(&mut self, wanted: WantedOperation, unsaved: &[DocumentEntry], context: &mut Context<'_, Self>) -> Result<(), String> {
        let question = wanted.question(unsaved, context);
        let asked = paths_of(unsaved);
        let service = context.weak_entity();
        let check = Self::answer_check(&wanted, |answer| answer == SAVE.id, context);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if service.update(answer_app, |this, update_context| this.follow_answer(wanted, asked, answer, update_context)).is_err() {
                tracing::debug!("a question was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Follows `answer` to the question that named the documents at `asked`, for an agent once it is known where the paths lead that the operation names
    /// (GITBASE-085).
    fn follow_answer(&mut self, wanted: WantedOperation, asked: BTreeSet<PathBuf>, answer: &'static str, context: &mut Context<'_, Self>) {
        self.question = None;
        if answer == CANCEL.id {
            return;
        }
        self.follow_answered(wanted, AfterLookUp::Answer { asked, answer }, context);
    }

    /// Carries out `answer` to the question that named the documents at `asked`; what follows has the number `number` if there is one. When others are unsaved
    /// by now, nothing starts and the question comes again; when none is, there is nothing left to ask (QUESTION-022).
    fn carry_out_answer(&mut self, number: Option<u64>, wanted: WantedOperation, asked: &BTreeSet<PathBuf>, answer: &str, context: &mut Context<'_, Self>) {
        if answer != SAVE.id {
            self.go_on_as(number, wanted, Some(asked), context);
            return;
        }
        match self.request(&wanted, context) {
            Ok((requested, _)) if !requested.documents.is_empty() && paths_of(&requested.documents) == *asked => {
                self.save_and_go_on(number, wanted, requested.documents, context);
            }
            Ok(_) | Err(_) => self.go_on_as(number, wanted, None, context),
        }
    }

    /// Saves `unsaved` and then looks again: what was changed while the files were written is asked about (QUESTION-023). When a save fails, or another program
    /// has changed a file and the user chooses Cancel (OUTSIDE-041), nothing starts, and the message bar says why. The files are saved on behalf of whoever is
    /// responsible, so that an agent that answered a person's question saves none that it may not use.
    fn save_and_go_on(&mut self, number: Option<u64>, wanted: WantedOperation, unsaved: Vec<DocumentEntry>, context: &mut Context<'_, Self>) {
        let origin = responsible_origin(&wanted, context);
        self.prepared_count = self.prepared_count.saturating_add(1);
        // The documents themselves are checked by who saves them.
        let check = Self::answer_check(&wanted, |_| false, context);
        let purpose = SavePurpose::before(move |check_app| check(SAVE.id, check_app));
        let saving = CommandDispatcher::run_for(context, origin, |origin_app| save_documents(unsaved, purpose, origin_app));
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let saved = saving.await;
                let origin = saved.as_ref().map_or(origin, |documents| documents.origin);
                let go_on = |this: &mut Self, update_context: &mut Context<'_, Self>| {
                    this.prepared_count = this.prepared_count.saturating_sub(1);
                    if let Err(problem) = saved.map_err(SaveProblem::into_message) {
                        let message = BarMessage::failure(wanted.command.kind(), &problem);
                        if let Some(number) = number {
                            this.operations.record(number, None, Some(message.text().to_owned()));
                        }
                        if this.is_wanted_current(&wanted) {
                            this.bar_message = Some(message);
                            update_context.notify();
                        } else {
                            tracing::debug!("a save that failed after another solution was opened was dropped");
                        }
                    } else {
                        this.go_on_as(number, wanted, None, update_context);
                    }
                    this.release_waiters();
                };
                let gone_on = task_context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| service.update(origin_app, go_on)));
                if gone_on.is_err() {
                    tracing::debug!("documents were saved for Git after its service was gone");
                }
            })
            .detach();
    }

    /// Does what [`Self::start_or_ask`] does after an answer, when everything may be different from when the command ran, and no command is there to say that
    /// it cannot go on; the status bar says it then. What was for a solution or repository that is no longer shown is dropped (GITBASE-015).
    fn go_on(&mut self, wanted: WantedOperation, left_out: Option<&BTreeSet<PathBuf>>, context: &mut Context<'_, Self>) {
        self.go_on_as(None, wanted, left_out, context);
    }

    /// Does what [`Self::go_on`] says for an operation that has the number `number` if it was looked up already where its paths lead.
    fn go_on_as(&mut self, number: Option<u64>, wanted: WantedOperation, left_out: Option<&BTreeSet<PathBuf>>, context: &mut Context<'_, Self>) {
        let kind = wanted.command.kind();
        if !self.is_wanted_current(&wanted) {
            tracing::debug!(?kind, "an operation that waited was dropped because another solution or repository is shown");
            if let Some(number) = number {
                self.operations.record(number, None, Some(STALE_OPERATION_PROBLEM.to_owned()));
            }
            return;
        }
        let outcome = self.check_command(wanted.command, context).and_then(|()| {
            if number.is_none() {
                return self.start_or_ask(wanted, left_out, context);
            }
            let (requested, _) = self.request(&wanted, context)?;
            self.start_or_ask_as(number, wanted, requested, left_out, context)
        });
        self.conclude(number, kind, outcome, context);
    }

    /// Returns whether `wanted` is still about the solution and repository that are shown (GITBASE-015).
    fn is_wanted_current(&self, wanted: &WantedOperation) -> bool {
        self.state.usable_snapshot().is_ok_and(|snapshot| wanted.is_for(self.folder.as_deref(), &snapshot.top_folder))
    }

    /// Returns the documents with unsaved changes whose files `operation` reads from the disk or replaces in the repository `snapshot` (GITBASE-050,
    /// GITBASE-051, GITCHANGES-040).
    #[expect(clippy::too_many_lines, reason = "the command that reads each file of the operation is chosen in one match, which reads best in order")]
    fn unsaved_documents_for(&self, operation: &GitOperation, snapshot: &RepositorySnapshot, app: &App) -> Vec<DocumentEntry> {
        let gitignore = RepositoryPath::from_bytes(b".gitignore".to_vec());
        let is_read = |entry: &DocumentEntry| {
            let Some(path) = snapshot.document_path(entry.path()) else { return false };
            match operation {
                GitOperation::Stage { paths } => paths.iter().any(|staged| staged.is_same_ignoring_case(&path)),
                GitOperation::StagePart { part } => part.path.is_same_ignoring_case(&path),
                GitOperation::Commit { scope: CommitScope::AllChanges | CommitScope::ChangesToKnownFiles, .. }
                | GitOperation::Amend { scope: CommitScope::AllChanges | CommitScope::ChangesToKnownFiles, .. }
                | GitOperation::Stash { .. }
                | GitOperation::ApplyStash { .. }
                | GitOperation::PopStash { .. }
                | GitOperation::Merge { .. }
                | GitOperation::Rebase { .. }
                | GitOperation::SwitchWithStash { .. }
                | GitOperation::CheckoutRemoteWithStash { .. }
                | GitOperation::CheckoutBranch { .. }
                | GitOperation::CheckoutRemoteBranch { .. }
                | GitOperation::CommitAndPush { scope: CommitScope::AllChanges | CommitScope::ChangesToKnownFiles, .. }
                | GitOperation::Pull { .. }
                | GitOperation::Sync { .. }
                | GitOperation::CommitAndSync { .. }
                | GitOperation::AbortOperation { .. }
                | GitOperation::ContinueOperation { .. }
                | GitOperation::SkipCommit { .. }
                | GitOperation::CheckoutCommit { .. }
                | GitOperation::RevertCommit { .. }
                | GitOperation::CherryPickCommit { .. }
                | GitOperation::ResetBranch { mode: ResetMode::DeleteChanges, .. }
                | GitOperation::UndoBranchChange { .. } => true,
                GitOperation::Commit { scope: CommitScope::Staged, .. }
                | GitOperation::Amend { scope: CommitScope::Staged, .. }
                | GitOperation::CommitAndPush { scope: CommitScope::Staged, .. }
                | GitOperation::Unstage { .. }
                | GitOperation::UnstagePart { .. }
                | GitOperation::SetIdentity { .. }
                | GitOperation::DeleteFile { .. }
                | GitOperation::DropStash { .. }
                | GitOperation::DropAllStashes
                | GitOperation::RestoreStash { .. }
                | GitOperation::RenameBranch { .. }
                | GitOperation::DeleteBranch { .. }
                | GitOperation::RestoreBranch { .. }
                | GitOperation::Fetch { .. }
                | GitOperation::Push { .. }
                | GitOperation::PushTags { .. }
                | GitOperation::ForcePush { .. }
                | GitOperation::AddRemote { .. }
                | GitOperation::EditRemote { .. }
                | GitOperation::RemoveRemote { .. }
                | GitOperation::DeleteRemoteBranch { .. }
                | GitOperation::ResetBranch { mode: ResetMode::KeepChanges, .. }
                | GitOperation::SquashCommits { .. }
                | GitOperation::NewTag { .. }
                | GitOperation::DeleteTag { .. }
                | GitOperation::PushTag { .. }
                | GitOperation::UnsetUpstream { .. }
                | GitOperation::AcceptMerge { .. }
                | GitOperation::AmendMessage { .. } => false,
                GitOperation::UndoChanges { restore, delete } => restore.iter().chain(delete).any(|changed| changed.is_same_ignoring_case(&path)),
                GitOperation::Ignore { .. } => path.is_same_ignoring_case(&gitignore),
                GitOperation::ResolveConflict { path: target, .. } => target.is_same_ignoring_case(&path),
                GitOperation::CreateBranch { is_checked_out, base, .. } => {
                    *is_checked_out && !matches!(base, BranchReference::Local(name) if snapshot.branch.as_deref() == Some(name.as_str()))
                }
            }
        };
        self.documents.read(app).documents().into_iter().filter(|entry| entry.is_file_document() && entry.is_dirty(app) && is_read(entry)).cloned().collect()
    }

    /// Starts the operation that waits first, unless one runs, and holds those that wait while a solution is read so that it can drop those of another
    /// repository (GITBASE-015, GITBASE-030). The documents an operation reads are saved before. One of an agent is checked again before all that
    /// (GITBASE-102).
    fn start_next_operation(&mut self, context: &mut Context<'_, Self>) {
        if self.state.snapshot().is_none() {
            return;
        }
        let Some((number, requested)) = self.operations.start_next() else { return };
        let allows_conflict_markers = self.confirmed_marker_stages.remove(&number);
        let RequestedOperation { operation, top_folder, documents, origin, claim, .. } = requested;
        self.dropped_stash = None;
        self.pending_deleted_branch = None;
        self.pending_undo = None;
        if self.bar_message.as_ref().is_some_and(|message| !message.is_warning()) {
            self.bar_message = None;
        }
        self.progress.running_is_long = false;
        self.progress.running_is_named = false;
        self.bar_naming = None;
        let kind = OperationKind::of(&operation);
        self.name_after_pause(number, kind, context);
        self.name_bar_after_pause(number, kind, context);
        if claim.is_none() && origin == CommandOrigin::User {
            self.end_waiting_for_person(context);
        }
        let origin = claim.as_ref().map_or(origin, |claim| claim.origin);
        let mut turn = OperationTurn { number, operation, top_folder, documents, origin, runner: self.operation_runner.clone(), allows_conflict_markers };
        let preparation = claim.is_none().then(|| turn.prepare(context));
        self.operation_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let preparation = match (preparation, &claim) {
                (Some(preparation), _) => Some(preparation),
                (None, Some(claim)) => {
                    Self::check_for_agent(&service, &mut turn, claim, |_, checked, prepare_context| checked.prepare(prepare_context), task_context).await
                }
                (None, None) => None,
            };
            if let Some(preparation) = preparation {
                Self::take_turn(&service, turn, (preparation, claim), task_context).await;
            }
        }));
        context.notify();
    }

    /// Checks the operation of `turn` once more for the agent of `claim` (GITBASE-101, GITBASE-102), and goes on with `go_on` at the same moment. When
    /// something speaks against it, the operation ends as failed, those behind it go on, and this returns `None`.
    async fn check_for_agent<T>(
        service: &WeakEntity<Self>,
        turn: &mut OperationTurn,
        claim: &AgentClaim,
        go_on: impl FnOnce(&mut Self, &mut OperationTurn, &mut Context<'_, Self>) -> T,
        context: &mut AsyncApp,
    ) -> Option<T> {
        let looked_up = Self::look_up_turn(service, claim, &turn.top_folder, context).await;
        let gone_on = service.update(context, |this, update_context| {
            let checked = looked_up.and_then(|runner| {
                this.check_turn(claim, &turn.top_folder, runner.is_some(), update_context)?;
                Ok(runner)
            });
            match checked {
                Ok(runner) => {
                    turn.runner = runner.or_else(|| turn.runner.take());
                    Some(go_on(this, turn, update_context))
                }
                Err(problem) => {
                    this.refuse_operation(turn.number, &problem, update_context);
                    StatusMessage::set(update_context, problem);
                    None
                }
            }
        });
        gone_on.unwrap_or_else(|error| {
            tracing::debug!(%error, "an agent's operation was checked after the Git service was gone");
            None
        })
    }

    /// Runs the operation of `turn` once `preparation` is done, and takes over how it ended. Saving can take as long as a person thinks about which version of
    /// a file is kept, so everything is checked again after it for the agent of `claim`, if there is one (GITBASE-102).
    async fn take_turn(
        service: &WeakEntity<Self>,
        mut turn: OperationTurn,
        (preparation, claim): (OperationPreparation, Option<AgentClaim>),
        context: &mut AsyncApp,
    ) {
        let has_to_wait = preparation.has_to_wait;
        let number = turn.number;
        let writing = match preparation.finish(&mut turn, context).await {
            Ok(writing) => writing,
            Err(problem) => {
                if service.update(context, |this, update_context| this.refuse_operation(number, &problem, update_context)).is_err() {
                    tracing::debug!("an operation could not be prepared after the Git service was gone");
                }
                return;
            }
        };
        let Ok(looking) = service.update(context, |this, update_context| this.look_before(&turn, update_context)) else {
            Evaluations::end_writing(writing, context).await;
            return;
        };
        let before = match looking {
            Some(looking) => Some(looking.await),
            None => None,
        };
        // Looking takes time as saving does, in which the agent can lose what it was allowed.
        let has_waited = has_to_wait || before.is_some();
        let run = |this: &mut Self, checked: &mut OperationTurn, run_context: &mut Context<'_, Self>| {
            if let Some(before) = before {
                this.untold_operations.start(checked.number, before);
            }
            this.run_operation(checked, run_context)
        };
        let running = match claim.filter(|_| has_waited) {
            Some(claim) => Self::check_for_agent(service, &mut turn, &claim, run, context).await,
            None => service.update(context, |this, update_context| run(this, &mut turn, update_context)).ok(),
        };
        let Some(running) = running else {
            Evaluations::end_writing(writing, context).await;
            return;
        };
        let outcome = match running {
            Some(outcome) => outcome.recv().await.ok(),
            None => None,
        };
        Evaluations::end_writing(writing, context).await;
        if service.update(context, |this, update_context| this.finish_operation(outcome, update_context)).is_err() {
            tracing::debug!("an operation ended after the Git service was gone");
        }
    }

    /// Looks in the background at the files that the operation of `turn` can change, when there is a language host that has to hear of them (DIAG-016).
    fn look_before(&self, turn: &OperationTurn, context: &Context<'_, Self>) -> Option<Task<WorkTreeBefore>> {
        let is_shown = self.state.snapshot().is_some_and(|snapshot| snapshot.top_folder == turn.top_folder);
        if !is_shown || !turn.operation.can_change_files(&turn.top_folder) || LanguageHost::client(context).is_none() {
            return None;
        }
        let state = Arc::clone(&self.state);
        Some(context.background_spawn(async move { WorkTreeBefore::look(state) }))
    }

    /// Has the operation of `turn` done, and returns where its outcome arrives.
    fn run_operation(&mut self, turn: &mut OperationTurn, context: &mut Context<'_, Self>) -> Option<Receiver<OperationOutcome>> {
        let (operation, runner, allows_conflict_markers) = (turn.operation.clone(), turn.runner.take(), turn.allows_conflict_markers);
        let top_folder = turn.top_folder.as_path();
        let commit = pending_commit_of(&operation);
        self.running_push_target = push_target_of(&operation);
        self.running_merge = if let GitOperation::AcceptMerge { merge } = &operation { Some(Arc::clone(merge)) } else { None };
        self.pending_drop = None;
        self.pending_switch = None;
        if let GitOperation::DropStash { stash } = &operation
            && let Some(found) = self.state.snapshot().and_then(|snapshot| find_stash(snapshot, stash))
        {
            self.pending_drop = Some(DroppedStash { top_folder: top_folder.to_path_buf(), stash: found.clone() });
        }
        if let GitOperation::CheckoutBranch { branch } = &operation {
            self.pending_switch =
                Some(PendingSwitch { top_folder: top_folder.to_path_buf(), branch: branch.clone(), kind: SwitchKind::Checkout, local_branch: None });
        }
        if let GitOperation::CheckoutRemoteBranch { remote_branch, local_branch } = &operation {
            self.pending_switch = Some(PendingSwitch {
                top_folder: top_folder.to_path_buf(),
                branch: remote_branch.clone(),
                kind: SwitchKind::Checkout,
                local_branch: Some(local_branch.clone()),
            });
        }
        if let GitOperation::Rebase { branch } = &operation {
            self.pending_switch =
                Some(PendingSwitch { top_folder: top_folder.to_path_buf(), branch: branch.clone(), kind: SwitchKind::Rebase, local_branch: None });
        }
        self.running_changed_paths = operation.changed_paths(top_folder);
        let runner = runner?;
        let running =
            if allows_conflict_markers { runner.start_confirmed_operation(top_folder, operation) } else { runner.start_operation(top_folder, operation) };
        self.identity.running_commit = commit;
        self.operations.set_canceller(running.canceller);
        self.operations.set_is_cancellable(running.is_cancellable);
        let number = self.operations.running().map(|started| started.number);
        let progress = running.progress;
        if let Some(number) = number {
            context
                .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                    while let Ok(reported) = progress.recv().await {
                        if service.update(task_context, |this, update_context| this.note_progress(number, &reported, update_context)).is_err() {
                            return;
                        }
                    }
                })
                .detach();
        }
        context.notify();
        Some(running.outcome)
    }

    /// Takes note of what Git reported about the operation `number` that runs, for the status bar, the message bar and automation (GITBASE-031,
    /// GITBASE-032).
    fn note_progress(&mut self, number: u64, reported: &OperationProgress, context: &mut Context<'_, Self>) {
        self.operations.set_progress(number, reported.clone());
        if self.operations.running().is_none_or(|running| running.number != number || !self.is_current_repository(&running.top_folder)) {
            return;
        }
        let text = reported.text();
        if let Some(named) = &mut self.status_texts
            && StatusMessage::text(context) == named.shown_text
            && StatusMessage::command(context).is_none()
        {
            named.shown_text = SharedString::from(text.clone());
            StatusMessage::set(context, named.shown_text.clone());
        }
        if self.progress.running_is_named && self.bar_message.as_ref().is_none_or(|message| !message.is_warning()) {
            self.bar_message = Some(BarMessage::information(text));
        }
        context.notify();
    }

    /// Ends the operation `number` before it has begun, because of `problem`: what could not be saved would be missing in it.
    fn refuse_operation(&mut self, number: u64, problem: &str, context: &mut Context<'_, Self>) {
        let Some(started) = self.operations.give_up() else { return };
        let message = BarMessage::failure(started.kind, problem);
        let is_current = self.is_current_repository(&started.top_folder);
        self.operations.record(number, None, Some(message.text().to_owned()));
        if is_current {
            self.bar_message = Some(message);
            if started.is_from_dialog {
                self.finish_branch_dialog_operation(false, Some(problem), context);
            }
        }
        self.go_on_after_operation(context);
    }

    /// Takes over that the operation that ran has ended with `outcome`, or that nobody knows how, and reads what it did.
    #[expect(clippy::too_many_lines, reason = "the end of an operation updates everything it touched in one place, which reads best in order")]
    fn finish_operation(&mut self, outcome: Option<OperationOutcome>, context: &mut Context<'_, Self>) {
        let is_commit = self
            .operations
            .running()
            .is_some_and(|running| matches!(running.kind, OperationKind::Commit | OperationKind::CommitAndPush | OperationKind::CommitAndSync));
        let is_stash = self.operations.running().is_some_and(|running| running.kind == OperationKind::Stash);
        let committed = match &outcome {
            Some(
                OperationOutcome::Succeeded { commit: Some(_) } | OperationOutcome::Reported { report: OperationReport::Pushed { after_commit: Some(_), .. } },
            ) => true,
            Some(OperationOutcome::Succeeded { .. }) if is_stash => true,
            Some(OperationOutcome::Failed { reason: FailureReason::AfterCommit, .. } | OperationOutcome::Stopped) if is_commit => true,
            Some(
                OperationOutcome::Succeeded { .. }
                | OperationOutcome::Reported { .. }
                | OperationOutcome::Stopped
                | OperationOutcome::Failed { .. }
                | OperationOutcome::Cancelled,
            )
            | None => false,
        };
        let is_unknown_author = matches!(&outcome, Some(OperationOutcome::Failed { reason: FailureReason::UnknownAuthor, .. }));
        let is_done = matches!(outcome, Some(OperationOutcome::Succeeded { .. }));
        if is_done {
            self.refs_epoch = self.refs_epoch.saturating_add(1);
        }
        let kind = self.operations.running().map(|running| running.kind);
        let failure_text = kind
            .and_then(|kind| BarMessage::for_outcome(kind, outcome.as_ref(), false))
            .filter(BarMessage::is_warning)
            .map(|message| message.text().to_owned());
        if let Some(merge) = self.running_merge.take() {
            merge.tell_end(if is_done { Ok(()) } else { Err(failure_text.clone().unwrap_or_else(|| "The merge was not accepted.".to_owned())) });
        }
        let changes_working_folder = self.operations.running().is_some_and(|running| running.is_followed_by_documents);
        let is_changes_in_the_way = matches!(&outcome, Some(OperationOutcome::Failed { reason: FailureReason::ChangesInTheWay { .. }, .. }));
        if kind == Some(OperationKind::DropStash) {
            if is_done {
                if let Some(dropped) = self.pending_drop.take() {
                    self.dropped_stash = Some(dropped);
                }
            } else {
                self.pending_drop = None;
            }
        }
        if matches!(kind, Some(OperationKind::Checkout | OperationKind::Rebase)) {
            let pending = self.pending_switch.take();
            if is_changes_in_the_way && pending.is_some() {
                self.refused_switch = pending;
            } else {
                self.refused_switch = None;
            }
        }
        let push_target = self.running_push_target.take();
        let push_failed = match (&outcome, &push_target) {
            (Some(OperationOutcome::Failed { message, .. }), Some(target)) if is_refused_push(message.as_str()) => Some(target.clone()),
            _ => None,
        };

        if let Some(running) = self.operations.running() {
            self.untold_operations.end(running.number);
        }
        let started = self.operations.end(outcome);
        if let Some(started) = started.as_ref().filter(|started| started.is_from_dialog)
            && self.is_current_repository(&started.top_folder)
        {
            self.finish_branch_dialog_operation(is_done, failure_text.as_deref(), context);
        }
        let (origin, started_top) = self.note_ended_commit(started, is_unknown_author, is_commit, committed, context);
        let changed_paths = mem::take(&mut self.running_changed_paths);
        let is_followed = started_top.as_deref().is_none_or(|top_folder| self.is_current_repository(top_folder));
        if is_followed {
            self.follow_operation_changes(changed_paths, changes_working_folder, context);
        }
        if is_followed && let (Some(target), Some(origin), Some(top_folder)) = (push_failed, origin, started_top) {
            self.ask_push_failed(target, origin, top_folder, context);
        }
        self.go_on_after_operation(context);
        if self.refresh(context).is_err() {
            // There is no solution whose repository could be read.
            drop_in_background(self.untold_operations.take_ended(), context);
            self.take_over_operations(true, context);
        }
    }

    /// Takes note that the operation ended with `started` known as a commit that `committed`: remembers a refused commit for want of an author, finishes
    /// the typed message of a commit that was made and resets Amend. Returns the origin and top folder of the operation.
    fn note_ended_commit(
        &mut self,
        started: Option<StartedOperation>,
        is_unknown_author: bool,
        is_commit: bool,
        committed: bool,
        context: &mut Context<'_, Self>,
    ) -> (Option<CommandOrigin>, Option<PathBuf>) {
        let attempted = self.identity.running_commit.take();
        if is_unknown_author
            && is_commit
            && let Some(commit) = attempted
        {
            self.identity.refused_commit = Some(commit);
        }
        let origin = started.as_ref().map(|started| started.origin);
        let started_top = started.as_ref().map(|started| started.top_folder.clone());
        if let Some(started) = started
            && let Some(typed) = started.typed_message.filter(|_| committed)
        {
            self.messages.finish_commit(&started.top_folder, &typed);
            self.write_messages_soon(context);
        }
        if committed && is_commit {
            self.amend = AmendState::default();
        }
        (origin, started_top)
    }

    /// Lets the open documents look at their files after an operation, however it ended, since one that failed or was cancelled can have written some before
    /// (GITBASE-052): those at `changed_paths`, and every document of the repository when the operation `changes_working_folder`.
    fn follow_operation_changes(&self, mut changed_paths: Vec<PathBuf>, changes_working_folder: bool, context: &mut Context<'_, Self>) {
        if changes_working_folder && let Some(snapshot) = self.state.snapshot() {
            for entry in self.documents.read(context).documents() {
                // A comparison can show a file that has no tab of its own.
                let beside = entry.second_view(context).map(|second| second.entry.path().to_path_buf());
                let own = entry.is_file_document().then(|| entry.path().to_path_buf());
                changed_paths.extend([own, beside].into_iter().flatten().filter(|path| snapshot.document_path(path).is_some()));
            }
        }
        if !changed_paths.is_empty() {
            follow_changed_files(&self.documents, &changed_paths, context);
        }
    }

    /// Asks after a refused push whether to pull and push again, only pull, or force push (GITREMOTE-042, GITREMOTE-044).
    fn ask_push_failed(&mut self, target: PushTarget, origin: CommandOrigin, top_folder: PathBuf, context: &mut Context<'_, Self>) {
        let is_force_push_allowed = SettingsRegistry::get(context, &ALLOW_FORCE_PUSH);
        let question = push_failed_question(&target.remote, &target.branch, is_force_push_allowed, origin);
        let service = context.weak_entity();
        let context_info = PushFailedContext { folder: self.folder.clone(), top_folder, origin, target };
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if service.update(answer_app, |this, update_context| this.follow_push_failed(&context_info, answer, update_context)).is_err() {
                tracing::debug!("a question after a refused push was answered after the Git service was gone");
            }
        };
        match QuestionService::ask(context, question, answered) {
            Ok(id) => self.question = Some(id),
            Err(error) => tracing::warn!(%error, "the question after a refused push could not be asked"),
        }
    }

    /// Carries out `answer` to the question after a refused push (GITREMOTE-042).
    fn follow_push_failed(&mut self, info: &PushFailedContext, answer: &str, context: &mut Context<'_, Self>) {
        self.question = None;
        if answer == CANCEL.id {
            return;
        }
        let is_same = self.state.usable_snapshot().is_ok_and(|snapshot| info.folder == self.folder && snapshot.top_folder == info.top_folder);
        if !is_same {
            StatusMessage::set(context, "Nothing was done, because another solution or repository was opened meanwhile.");
            return;
        }
        let (command, arguments) = match answer {
            PULL_THEN_PUSH_ANSWER => (OperationCommand::Sync, CommandArguments::default().with("remote", info.target.remote.as_str())),
            PULL_ANSWER => (OperationCommand::Pull, CommandArguments::default().with("remote", info.target.remote.as_str())),
            FORCE_PUSH_ANSWER => (OperationCommand::ForcePush, CommandArguments::default().with("remote", info.target.remote.as_str())),
            _ => return,
        };
        let wanted = WantedOperation {
            part: None,
            merge: None,
            command,
            arguments,
            folder: info.folder.clone(),
            top_folder: info.top_folder.clone(),
            origin: info.origin,
            message: None,
            from_dialog: false,
        };
        self.go_on(wanted, None, context);
    }

    /// Cleans up after the operation that ran, and starts the next one.
    fn go_on_after_operation(&mut self, context: &mut Context<'_, Self>) {
        self.naming = None;
        self.bar_naming = None;
        self.progress.running_is_long = false;
        self.progress.running_is_named = false;
        self.closing = None;
        self.restore_status_text(context);
        self.start_next_operation(context);
        self.release_waiters();
        context.notify();
    }

    /// Notes how the operations went whose effect is part of the state now, and with `is_unread_too` all others that have ended.
    #[expect(clippy::too_many_lines, reason = "the outcome of each ended operation becomes its state, message and offers in one place")]
    fn take_over_operations(&mut self, is_unread_too: bool, context: &mut Context<'_, Self>) {
        let has_changes = self.state.counts().is_some_and(|counts| counts.changes > 0);
        for ended in self.operations.take_over(is_unread_too) {
            let is_current = self.is_current_repository(&ended.started.top_folder);
            let is_done = matches!(ended.outcome, Some(OperationOutcome::Succeeded { .. }));
            let mut message = match &ended.outcome {
                Some(OperationOutcome::Stopped) => {
                    let conflicts = self.state.counts().map_or(0, |counts| counts.unmerged);
                    Some(BarMessage::stopped(ended.started.kind, conflicts))
                }
                _ => BarMessage::for_outcome(ended.started.kind, ended.outcome.as_ref(), ended.started.is_finishing && has_changes),
            };
            if is_done
                && matches!(ended.started.kind, OperationKind::ResetBranch | OperationKind::Squash | OperationKind::AmendMessage)
                && let Some(commit) = &ended.started.undo_commit
            {
                if is_current {
                    let snapshot = self.state.snapshot();
                    let branch = snapshot.and_then(|snapshot| snapshot.branch.clone());
                    let head = snapshot.and_then(|snapshot| snapshot.commit.clone()).unwrap_or_default();
                    self.pending_undo = Some(PendingUndo { top_folder: ended.started.top_folder.clone(), branch, head, commit: commit.clone() });
                }
                let action = BarAction { label: "Undo", command: UNDO_BRANCH_CHANGE, arguments: CommandArguments::default().with("commit", commit.clone()) };
                message = message.map(|message| message.with_action(action));
            }
            match (&ended.started.branch_outcome, is_done && is_current) {
                (Some(BranchOutcome::Deleted { branch, commit }), true) => {
                    self.pending_deleted_branch =
                        Some(DeletedBranch { top_folder: ended.started.top_folder.clone(), branch: branch.clone(), commit: commit.clone() });
                    let action = BarAction { label: "Undo", command: RESTORE_DELETED_BRANCH, arguments: CommandArguments::default() };
                    message = Some(BarMessage::information_with_action(format!("Branch {branch} was deleted."), action));
                }
                (Some(BranchOutcome::Restored { branch }), true) => {
                    message = Some(BarMessage::information(format!("Branch {branch} was restored.")));
                }
                _ => {}
            }
            if is_done && let Some(text) = ended.started.success_message.clone() {
                let has_undo = ended.started.kind == OperationKind::DropStash
                    && self.dropped_stash.as_ref().is_some_and(|dropped| dropped.top_folder == ended.started.top_folder);
                message = Some(if has_undo {
                    let action =
                        BarAction { label: "Undo", command: OperationCommand::RestoreDroppedStash.command().id, arguments: CommandArguments::default() };
                    BarMessage::information_with_action(text, action)
                } else {
                    BarMessage::information(text)
                });
            }
            let is_switch_refusal = matches!(ended.started.kind, OperationKind::Checkout | OperationKind::Rebase)
                && matches!(&ended.outcome, Some(OperationOutcome::Failed { reason: FailureReason::ChangesInTheWay { .. }, .. }));
            if is_switch_refusal {
                self.refused_switch = self.refused_switch.take().filter(|pending| pending.top_folder == ended.started.top_folder);
                if !is_current {
                    self.refused_switch = None;
                } else if self.refused_switch.is_some() {
                    let problem = "Uncommitted changes are in the way.".to_owned();
                    self.operations.record(ended.started.number, ended.outcome.as_ref(), Some(problem));
                    self.ask_switch_after_refusal(ended.started.origin, context);
                    continue;
                }
            }
            if let Some(details) = message.as_ref().and_then(BarMessage::details)
                && let Some(output) = &self.output
            {
                output.append([OutputEntry { text: details.as_str().to_owned(), project_number: None, message: None }]);
            }
            let problem = message.as_ref().filter(|message| message.is_warning()).map(|message| message.text().to_owned());
            self.operations.record(ended.started.number, ended.outcome.as_ref(), problem);
            if is_current {
                let is_conflict_warning = self.bar_message.as_ref().is_some_and(BarMessage::clears_when_conflicts_are_gone)
                    && self.state.counts().is_some_and(|counts| counts.unmerged > 0);
                if message.is_some() || !is_conflict_warning {
                    self.bar_message = message;
                }
            }
            let is_identity_write = self.identity.retry.as_ref().is_some_and(|retry| retry.identity_operation == ended.started.number);
            if is_identity_write {
                let retry = self.identity.retry.take();
                if is_current
                    && is_done
                    && let Some(retry) = retry
                {
                    self.go_on(retry.wanted, None, context);
                }
            }
            let is_refused_commit =
                is_commit_kind(ended.started.kind) && matches!(&ended.outcome, Some(OperationOutcome::Failed { reason: FailureReason::UnknownAuthor, .. }));
            if is_refused_commit {
                let pending = self.identity.refused_commit.take();
                if is_current && let Some(pending) = pending {
                    self.show_identity_dialog_after_refusal(ended.started.origin, pending, context);
                }
            }
        }
        if self.bar_message.as_ref().is_some_and(BarMessage::clears_when_conflicts_are_gone) && self.state.counts().is_some_and(|counts| counts.unmerged == 0) {
            self.bar_message = None;
            context.notify();
        }
    }

    /// Asks the question of GITBRANCH-022 for the branch switch that Git refused because uncommitted changes are in the way.
    fn ask_switch_after_refusal(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(pending) = self.refused_switch.take() else { return };
        let built = {
            let Ok(snapshot) = self.state.usable_snapshot() else { return };
            let facts = SwitchFacts::of(snapshot, &pending.branch, pending.kind);
            let question = switch_question(snapshot, &facts, origin);
            (question, facts)
        };
        let (question, facts) = built;
        if let Err(error) = self.ask_switch_question(question, pending, &facts, context) {
            tracing::warn!(%error, "the question about changes in the way cannot be asked");
            StatusMessage::set(context, error);
        }
    }

    /// Asks `question` about the branch switch of `switch`, whose facts are `facts` (GITBRANCH-022, GITBRANCH-063).
    fn ask_switch_question(&mut self, question: Question, switch: PendingSwitch, facts: &SwitchFacts, context: &mut Context<'_, Self>) -> Result<(), String> {
        let service = context.weak_entity();
        let asked_facts = facts.clone();
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if service.update(answer_app, |this, update_context| this.follow_switch_question(switch.clone(), &asked_facts, answer, update_context)).is_err() {
                tracing::debug!("a question was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask(context, question, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Carries out `answer` to the question about changes in the way of switching to a branch (GITBRANCH-022, GITBRANCH-063).
    #[expect(clippy::too_many_lines, reason = "the answers and re-checks of the question about changes in the way are read together")]
    fn follow_switch_question(&mut self, switch: PendingSwitch, asked: &SwitchFacts, answer: &str, context: &mut Context<'_, Self>) {
        self.question = None;
        let is_reapply = answer == STASH_AND_REAPPLY_ANSWER;
        let is_leave = answer == STASH_AND_LEAVE_ANSWER;
        if !is_reapply && !is_leave {
            context.notify();
            return;
        }
        let origin = CommandDispatcher::origin(context);
        let command = match switch.kind {
            SwitchKind::Checkout => OperationCommand::CheckoutBranch,
            SwitchKind::Rebase => OperationCommand::RebaseBranch,
        };
        let arguments = CommandArguments::default().with("branch", switch.branch.clone());
        let next = {
            let Ok(snapshot) = self.state.usable_snapshot() else {
                StatusMessage::set(context, "No solution is open.");
                return;
            };
            if snapshot.top_folder != switch.top_folder || snapshot.branch != asked.current {
                StatusMessage::set(context, "Nothing was done, because another branch, solution or repository was opened meanwhile.");
                return;
            }
            let current = SwitchFacts::of(snapshot, &switch.branch, switch.kind);
            if current != *asked {
                let question = switch_question(snapshot, &current, origin);
                (Some(question), current, false)
            } else if current.files.is_empty() {
                (None, current, true)
            } else {
                (None, current, false)
            }
        };
        let (question, current, is_clean) = next;
        if let Some(question) = question {
            if let Err(error) = self.ask_switch_question(question, switch, &current, context) {
                StatusMessage::set(context, error);
            }
            return;
        }
        let operation = if is_clean {
            match (switch.kind, &switch.local_branch) {
                (SwitchKind::Checkout, Some(local_branch)) => {
                    GitOperation::CheckoutRemoteBranch { remote_branch: switch.branch, local_branch: local_branch.clone() }
                }
                (SwitchKind::Checkout, None) => GitOperation::CheckoutBranch { branch: switch.branch },
                (SwitchKind::Rebase, _) => GitOperation::Rebase { branch: switch.branch },
            }
        } else {
            let reapply = if is_reapply { StashReapply::Reapply } else { StashReapply::Leave };
            match (switch.kind, &switch.local_branch) {
                (SwitchKind::Checkout, Some(local_branch)) => {
                    GitOperation::CheckoutRemoteWithStash { remote_branch: switch.branch, local_branch: local_branch.clone(), reapply }
                }
                _ => GitOperation::SwitchWithStash { branch: switch.branch, kind: switch.kind, reapply },
            }
        };
        if let Err(problem) = self.operations.check_can_start(OperationKind::of(&operation)) {
            StatusMessage::set(context, problem);
            return;
        }
        let requested = RequestedOperation {
            operation,
            top_folder: current.top_folder,
            documents: Vec::new(),
            origin,
            typed_message: None,
            is_finishing: false,
            success_message: None,
            is_from_dialog: false,
            branch_outcome: None,
            undo_commit: None,
            claim: matches!(origin, CommandOrigin::Agent(_)).then(|| AgentClaim {
                origin,
                command,
                arguments,
                folder: self.folder.clone(),
                places: BTreeSet::new(),
            }),
        };
        self.start_requested(None, requested, context);
    }

    /// Returns whether `top_folder` is the repository that is shown now; a result of another one is dropped (GITBASE-015).
    pub(crate) fn is_current_repository(&self, top_folder: &Path) -> bool {
        self.state.snapshot().is_some_and(|snapshot| snapshot.top_folder == top_folder)
    }

    /// Shows in the message bar that a file was renamed and offers to stage the rename, while both names are changes, and takes the offer away once the
    /// rename is staged or is no change any more (GITCHANGES-066).
    ///
    /// `read_rename_epoch` is the epoch of the last rename report when the read of the state that is judged began. A read that began before the report
    /// cannot know the rename yet, so it leaves the offer waiting for the read that follows.
    fn update_rename_offer(&mut self, read_rename_epoch: u64, context: &mut Context<'_, Self>) {
        let Some(pending) = self.pending_rename.clone() else { return };
        if pending.epoch > read_rename_epoch {
            return;
        }
        let Some(snapshot) = self.state.snapshot() else { return };
        let old_rel = snapshot.named_place(&pending.old.to_string_lossy()).ok().flatten();
        let new_rel = snapshot.named_place(&pending.new.to_string_lossy()).ok().flatten();
        let is_offer = |message: &BarMessage| message.action().is_some_and(|action| action.command == STAGE_RENAME);
        let (Some(old_rel), Some(new_rel)) = (old_rel, new_rel) else {
            self.pending_rename = None;
            if self.bar_message.as_ref().is_some_and(is_offer) {
                self.bar_message = None;
                context.notify();
            }
            return;
        };
        let is_in_changes = |is_old: bool, kinds: &[ChangeKind]| {
            let path = if is_old { &old_rel } else { &new_rel };
            snapshot.files.iter().any(|file| {
                file.section == ChangeSection::Changes
                    && kinds.contains(&file.kind)
                    && (file.path == *path || (is_old && file.kind == ChangeKind::Renamed && file.old_path.as_ref() == Some(path)))
            })
        };
        let is_staged = |is_old: bool| {
            let path = if is_old { &old_rel } else { &new_rel };
            snapshot.files.iter().any(|file| file.section == ChangeSection::Staged && (file.path == *path || (is_old && file.old_path.as_ref() == Some(path))))
        };
        let is_renamed_away = is_in_changes(true, &[ChangeKind::Deleted, ChangeKind::Renamed]);
        let is_added = is_in_changes(false, &[ChangeKind::Added, ChangeKind::Renamed]);
        if is_renamed_away && is_added {
            let action = BarAction {
                label: "Stage the Rename",
                command: STAGE_RENAME,
                arguments: CommandArguments::default()
                    .with("oldPath", pending.old.to_string_lossy().into_owned())
                    .with("path", pending.new.to_string_lossy().into_owned()),
            };
            let message = BarMessage::information_with_action(format!("{} was renamed to {}.", old_rel.to_shown_text(), new_rel.to_shown_text()), action);
            if self.bar_message.as_ref() != Some(&message) && self.bar_message.as_ref().is_none_or(|current| !current.is_warning()) {
                self.bar_message = Some(message);
                context.notify();
            }
            return;
        }
        let is_staged_now = is_staged(true) || is_staged(false);
        let is_gone = !snapshot
            .files
            .iter()
            .any(|file| file.path == old_rel || file.path == new_rel || file.old_path.as_ref() == Some(&old_rel) || file.old_path.as_ref() == Some(&new_rel));
        if is_staged_now || is_gone {
            self.pending_rename = None;
            if self.bar_message.as_ref().is_some_and(is_offer) {
                self.bar_message = None;
                context.notify();
            }
        }
    }

    /// Returns the text that names the operation that runs, with what Git reported when it has (GITBASE-031).
    fn running_text(&self, kind: OperationKind) -> String {
        self.operations.running_progress().map_or_else(|| format!("{}...", kind.activity()), OperationProgress::text)
    }

    /// Notes which stash row the Git Changes window has selected (GITSTASH-030).
    pub(crate) fn set_selected_stash(&mut self, stash: Option<String>) {
        self.selected_stash = stash;
    }

    /// Returns the stash whose details the tool window shows, if any (GITSTASH-026).
    pub(crate) fn viewed_stash(&self) -> Option<&Stash> {
        self.viewed_stash.as_ref().filter(|viewed| self.is_current_repository(&viewed.top_folder)).map(|viewed| &viewed.stash)
    }

    /// Returns the place of the stash with the commit `id` in the shown repository, such as `stash@{0}`, or `None` when it is not there (GITSTASH-026).
    pub(crate) fn stash_place(&self, id: &str) -> Option<String> {
        let snapshot = self.state.snapshot()?;
        let index = snapshot.stashes.iter().position(|stash| stash.id == id)?;
        Some(format!("stash@{{{index}}}"))
    }

    /// Returns the files of the commit or stash that `git.commit-files` read last (GITHISTORY-091).
    pub(crate) fn commit_files(&self) -> &CommitFilesState {
        &self.commit_files
    }

    /// Returns the state `git.stashes` with the part `part` of its list (GITSTASH-030).
    fn stashes_json(&self, part: StatePart) -> Value {
        let snapshot = self.state.snapshot();
        let stashes = snapshot.map_or(&[][..], |snapshot| &snapshot.stashes);
        let listed = part.read_items(stashes.iter().skip(part.start()).map(Stash::to_json));
        let details = self.viewed_stash.as_ref().filter(|viewed| snapshot.is_some_and(|snapshot| snapshot.top_folder == viewed.top_folder)).map(|viewed| {
            let place = snapshot
                .and_then(|snapshot| snapshot.stashes.iter().position(|stash| stash.id == viewed.stash.id))
                .map_or_else(|| viewed.stash.place.clone(), |index| format!("stash@{{{index}}}"));
            let mut value = viewed.stash.to_json();
            if let Some(fields) = value.as_object_mut() {
                fields.insert("place".to_owned(), Value::String(place));
                fields.insert("firstLine".to_owned(), Value::String(viewed.stash.first_line().to_owned()));
            }
            value
        });
        json!({
            "stashes": listed,
            "stashCount": stashes.len(),
            "firstStash": part.start(),
            "stateNumber": self.state_number,
            "selectedStash": self.selected_stash,
            "details": details,
        })
    }

    /// Returns the state `git.commit-files` with the part `part` of its list (GITHISTORY-091).
    fn commit_files_json(&self, part: StatePart, app: &App) -> Value {
        self.commit_files.to_json(part, app)
    }

    /// Tells the state `git.commit-files` that the files of `commit` are being read (GITHISTORY-091).
    pub(crate) fn begin_commit_files(&mut self, commit: &str, context: &mut Context<'_, Self>) {
        self.commit_files_generation = self.commit_files_generation.saturating_add(1);
        let state_number = self.commit_files.state_number.saturating_add(1);
        self.commit_files = CommitFilesState { commit: Some(commit.to_owned()), files: Arc::default(), is_loading: true, problem: None, state_number };
        context.notify();
    }

    /// Puts the files of `commit`, sorted by path, or why they could not be read, into the state `git.commit-files` (GITHISTORY-091).
    pub(crate) fn show_commit_files(&mut self, commit: &str, files: Result<Arc<[CommitFile]>, String>, context: &mut Context<'_, Self>) {
        let (files, problem) = match files {
            Ok(read) => (read, None),
            Err(problem) => (Arc::default(), Some(problem)),
        };
        let state_number = self.commit_files.state_number.saturating_add(1);
        self.commit_files = CommitFilesState { commit: Some(commit.to_owned()), files, is_loading: false, problem, state_number };
        context.notify();
    }

    /// Reads the files of the commit `arguments` names into `git.commit-files` (GITHISTORY-091, GITSTASH-030).
    fn start_commit_files(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let commit = arguments.get("commit").map(str::trim).filter(|commit| !commit.is_empty()).ok_or_else(|| "The commit is missing.".to_owned())?;
        let snapshot = self.state.usable_snapshot()?;
        let top_folder = snapshot.top_folder.clone();
        self.load_commit_files(&top_folder, commit.to_owned(), context);
        Ok(())
    }

    /// Starts reading the files of the commit `commit` in the repository at `top_folder`, and takes them over when they arrive (GITHISTORY-091).
    fn load_commit_files(&mut self, top_folder: &Path, commit: String, context: &mut Context<'_, Self>) {
        self.commit_files_generation = self.commit_files_generation.saturating_add(1);
        let generation = self.commit_files_generation;
        let state_number = self.commit_files.state_number;
        self.commit_files = CommitFilesState { commit: Some(commit.clone()), files: Arc::default(), is_loading: true, problem: None, state_number };
        context.notify();
        let reader = Arc::clone(&self.reader);
        let folder = top_folder.to_path_buf();
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let reading = async move { reader.read_commit_files(&folder, &commit).map(sorted_by_path) };
                let read = task_context.background_spawn(reading).await;
                let finished = service.update(task_context, |this, update_context| {
                    if this.commit_files_generation != generation {
                        return;
                    }
                    this.commit_files.is_loading = false;
                    this.commit_files.state_number = this.commit_files.state_number.saturating_add(1);
                    match read {
                        Ok(files) => {
                            this.commit_files.files = files;
                            this.commit_files.problem = None;
                        }
                        Err(message) => {
                            this.commit_files.files = Arc::default();
                            this.commit_files.problem = Some(unreadable_files(message.reason()));
                        }
                    }
                    update_context.notify();
                });
                if finished.is_err() {
                    tracing::debug!("the files of a commit arrived after the Git service was gone");
                }
            })
            .detach();
    }

    /// Opens the details of the stash that `arguments` names, or of the selected stash row, in their tool window (GITSTASH-026).
    pub(crate) fn view_stash_changes(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let snapshot = self.state.usable_snapshot()?;
        let id = arguments.get("stash").map(str::to_owned).or_else(|| self.selected_stash.clone()).ok_or_else(|| "A stash is needed.".to_owned())?;
        let stash = find_stash(snapshot, &id).cloned().ok_or_else(|| format!("There is no stash with commit {id}."))?;
        let top_folder = snapshot.top_folder.clone();
        self.viewed_stash = Some(ViewedStash { top_folder: top_folder.clone(), stash: stash.clone() });
        self.load_commit_files(&top_folder, stash.id, context);
        context.notify();
        Ok(())
    }

    /// Returns whether no operation runs, waits or is about to start.
    fn is_idle(&self) -> bool {
        self.prepared_count == 0 && self.operations.is_idle()
    }

    /// Lets those go on that wait until no operation runs or waits, if so.
    fn release_waiters(&mut self) {
        if self.is_idle() {
            for waiter in self.idle_waiters.drain(..) {
                waiter.close();
            }
        }
    }

    /// Names the operation of `kind` that has just started in the status bar, when it still runs after a while (GITBASE-031).
    fn name_after_pause(&mut self, number: u64, kind: OperationKind, context: &Context<'_, Self>) {
        let pause = context.background_executor().timer(SHORT_OPERATION);
        self.naming = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            pause.await;
            let named = service.update(task_context, |this, update_context| {
                if this.operations.running().is_none_or(|running| running.number != number || !this.is_current_repository(&running.top_folder)) {
                    return;
                }
                this.progress.running_is_long = true;
                let before = StatusMessage::current(update_context);
                let shown_text: SharedString = this.running_text(kind).into();
                StatusMessage::set(update_context, shown_text.clone());
                this.status_texts = Some(NamedStatusText { before, shown_text });
                update_context.notify();
            });
            if named.is_err() {
                tracing::debug!("the Git service was gone before its operation took long");
            }
        }));
    }

    /// Names the operation of `kind` that has just started in the message bar and offers Cancel, when it still runs after a while (GITBASE-032).
    fn name_bar_after_pause(&mut self, number: u64, kind: OperationKind, context: &Context<'_, Self>) {
        let pause = context.background_executor().timer(BAR_NAMING_DELAY);
        self.bar_naming = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            pause.await;
            let named = service.update(task_context, |this, update_context| {
                if this.operations.running().is_none_or(|running| running.number != number || !this.is_current_repository(&running.top_folder)) {
                    return;
                }
                this.progress.running_is_named = true;
                if this.bar_message.as_ref().is_none_or(|message| !message.is_warning()) {
                    this.bar_message = Some(BarMessage::information(this.running_text(kind)));
                }
                update_context.notify();
            });
            if named.is_err() {
                tracing::debug!("the Git service was gone before its operation was named in the message bar");
            }
        }));
    }

    /// Gives the operation that runs, if any, some more time after its solution was closed, and then cancels it if it can be (GITBASE-033).
    fn close_operation(&mut self, context: &Context<'_, Self>) {
        let Some(number) = self.operations.running().map(|running| running.number) else { return };
        let patience = context.background_executor().timer(CLOSING_PATIENCE);
        self.closing = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            patience.await;
            let cancelled = service.update(task_context, |this, update_context| {
                if this.operations.running().is_some_and(|running| running.number == number) && this.operations.cancel() {
                    update_context.notify();
                }
            });
            if cancelled.is_err() {
                tracing::debug!("the Git service was gone before the operation of a closed solution took too long");
            }
        }));
    }

    /// Returns why the operation that runs cannot be cancelled now, if it cannot: none runs in the shown repository (GITBASE-015), or the one that
    /// runs cannot be stopped (GITBASE-032).
    fn check_can_cancel(&self) -> Result<(), String> {
        if self.operations.running().is_some_and(|running| !self.is_current_repository(&running.top_folder)) {
            return Err("There is no operation to cancel.".to_owned());
        }
        self.operations.check_can_cancel()
    }

    /// Asks the operation that runs to stop (GITBASE-032).
    fn cancel_operation(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_cancel()?;
        if self.operations.cancel() {
            context.notify();
        }
        Ok(())
    }

    /// Returns why the message bar cannot be closed, if so.
    fn check_message(&self) -> Result<(), String> {
        if self.bar_message.is_some() { Ok(()) } else { Err("There is no message to close.".to_owned()) }
    }

    /// Closes the message bar.
    fn close_message(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_message()?;
        self.bar_message = None;
        context.notify();
        Ok(())
    }

    /// Replaces the text of the message box by `text`.
    fn set_message(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.messages.set_text(text) {
            return Err("There is no repository that a commit message could be for.".to_owned());
        }
        self.write_messages_soon(context);
        context.notify();
        Ok(())
    }

    /// Shows the commit message of the repository that was read, and fills it with the one that Git prepared for a merge (GITCONFLICT-025).
    fn show_message(&mut self, context: &Context<'_, Self>) {
        let Some(snapshot) = self.state.snapshot() else { return };
        let Some(loaded) = self.messages.show(&snapshot.top_folder) else {
            // The message of a rebase is for a commit that only Git itself makes, and a merge that still has conflicts is not ready for its message.
            let is_rebase = snapshot.ongoing_operation.as_ref().is_some_and(|operation| operation.kind == OngoingOperationKind::Rebase);
            let has_conflicts = snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged);
            self.messages.fill_in(snapshot.prepared_message.as_deref().filter(|_| !is_rebase && !has_conflicts));
            return;
        };
        let top_folder = snapshot.top_folder.clone();
        self.loading = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let text = loaded.recv().await.unwrap_or_default();
            let shown = service.update(task_context, |this, update_context| {
                this.messages.finish_loading(&top_folder, text);
                if this.messages.is_shown(&top_folder) {
                    this.show_message(update_context);
                }
                update_context.notify();
            });
            if shown.is_err() {
                tracing::debug!("the Git service was gone before an unfinished commit message was read");
            }
        }));
    }

    /// Writes the commit messages that have changed after [`WRITE_DELAY`], unless that is under way.
    fn write_messages_soon(&mut self, context: &Context<'_, Self>) {
        if self.writing.is_some() || !self.messages.has_unwritten() {
            return;
        }
        let delay = context.background_executor().timer(WRITE_DELAY);
        self.writing = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            delay.await;
            let Ok(written) = service.update(task_context, |this, _| this.messages.order_writes()) else { return };
            let _closed = written.recv().await;
            let gone_on = service.update(task_context, |this, update_context| {
                this.writing = None;
                this.write_messages_soon(update_context);
            });
            if gone_on.is_err() {
                tracing::debug!("the Git service was gone before the commit messages were written");
            }
        }));
    }

    /// Follows `folders`, and no others any more.
    fn follow_folders(&self, folders: Vec<PathBuf>) {
        if self.followed_folders.try_send(folders).is_err() {
            tracing::debug!("no folders can be followed");
        }
    }
}

/// Returns what the message bar says when all `count` stashes were dropped.
fn dropped_stashes_message(count: usize) -> String {
    if count == 1 { "The stash was dropped.".to_owned() } else { format!("All {count} stashes were dropped.") }
}

/// Returns what the message bar says when `operation` succeeds, when it says more than that a commit was made (GITSTASH-011, GITSTASH-024).
fn success_message_of(operation: &GitOperation, snapshot: &RepositorySnapshot) -> Option<String> {
    match operation {
        GitOperation::Stash { kind, .. } => {
            let count = stashed_file_count(snapshot, *kind == StashKind::KeepStaged);
            Some(format!("Stashed {count} {}.", files_word(count)))
        }
        GitOperation::DropStash { .. } => Some("The stash was dropped.".to_owned()),
        GitOperation::DropAllStashes => Some(dropped_stashes_message(snapshot.stashes.len())),
        GitOperation::RestoreStash { .. } => Some("The stash was restored.".to_owned()),
        GitOperation::Stage { .. }
        | GitOperation::Unstage { .. }
        | GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::Commit { .. }
        | GitOperation::SetIdentity { .. }
        | GitOperation::UndoChanges { .. }
        | GitOperation::Ignore { .. }
        | GitOperation::DeleteFile { .. }
        | GitOperation::Amend { .. }
        | GitOperation::ApplyStash { .. }
        | GitOperation::PopStash { .. }
        | GitOperation::Merge { .. }
        | GitOperation::Rebase { .. }
        | GitOperation::SwitchWithStash { .. }
        | GitOperation::CheckoutRemoteWithStash { .. }
        | GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. }
        | GitOperation::Fetch { .. }
        | GitOperation::Pull { .. }
        | GitOperation::Push { .. }
        | GitOperation::PushTags { .. }
        | GitOperation::ForcePush { .. }
        | GitOperation::Sync { .. }
        | GitOperation::CommitAndPush { .. }
        | GitOperation::CommitAndSync { .. }
        | GitOperation::AbortOperation { .. }
        | GitOperation::ContinueOperation { .. }
        | GitOperation::SkipCommit { .. }
        | GitOperation::ResolveConflict { .. }
        | GitOperation::AcceptMerge { .. }
        | GitOperation::AddRemote { .. }
        | GitOperation::EditRemote { .. }
        | GitOperation::RemoveRemote { .. }
        | GitOperation::DeleteRemoteBranch { .. }
        | GitOperation::CheckoutCommit { .. }
        | GitOperation::RevertCommit { .. }
        | GitOperation::ResetBranch { .. }
        | GitOperation::CherryPickCommit { .. }
        | GitOperation::SquashCommits { .. }
        | GitOperation::NewTag { .. }
        | GitOperation::DeleteTag { .. }
        | GitOperation::PushTag { .. }
        | GitOperation::UnsetUpstream { .. }
        | GitOperation::AmendMessage { .. }
        | GitOperation::UndoBranchChange { .. } => None,
    }
}

/// Waits for the result of `running` and finds out everything that takes long from it, where `known` is the state before. The language host hears of the files
/// that operations have changed before the result is there (DIAG-016).
async fn end_read(
    running: RunningRead,
    known: Arc<RepositoryState>,
    reader: Arc<dyn RepositoryReader>,
    telling: Option<ChangedFileTelling>,
    executor: BackgroundExecutor,
) -> EndedRead {
    let reading = running.result.recv().await.ok();
    // Naming the whole value here keeps what ends the read until the result is there.
    drop(running);
    let data_folders = reading.as_ref().map_or_else(Vec::new, closed_folders);
    let no_branch = count_no_branch(reader.as_ref(), reading.as_ref());
    let has_reading = reading.is_some();
    let state = known.after_read(reading);
    let told = match telling {
        Some(telling) => {
            let after = has_reading.then(|| state.as_ref().unwrap_or(&known).snapshot()).flatten();
            Some(telling.finish(after).await)
        }
        None => None,
    };
    EndedRead { data_folders, state: BackgroundDrop::new(state, executor), no_branch, told }
}

/// Returns what the read `reading` counted of the commits that the checked-out commit has on no branch and no branch of the server (GITBRANCH-033).
fn count_no_branch(reader: &dyn RepositoryReader, reading: Option<&RepositoryReading>) -> CountedNoBranch {
    let Some(snapshot) = reading.and_then(RepositoryReading::snapshot) else {
        return CountedNoBranch { has_reading: reading.is_some(), count: None };
    };
    let count = if snapshot.branch.is_none() {
        snapshot.commit.as_deref().and_then(|commit| match reader.count_commits_on_no_branch(&snapshot.top_folder) {
            Ok(count) => Some(NoBranchCount { top_folder: snapshot.top_folder.clone(), commit: commit.to_owned(), count }),
            Err(error) => {
                tracing::warn!(%error, "the commits on no branch could not be counted");
                None
            }
        })
    } else {
        None
    };
    CountedNoBranch { has_reading: true, count }
}

/// Returns the folders that hold the data of the repository that `reading` found, closed to agents by the name Git has for them and by the one behind links
/// (GITBASE-098). It looks at the disk.
fn closed_folders(reading: &RepositoryReading) -> Vec<ClosedFolder> {
    let folders = reading.snapshot().map_or(&[][..], |snapshot| &snapshot.data_folders);
    folders.iter().map(|folder| ClosedFolder::new(folder, GIT_FOLDER_REFUSAL).follow()).collect()
}

/// Returns whether the operation that ended is one that makes a commit: Commit, Amend, Commit and Push or Commit and Sync.
const fn is_commit_kind(kind: OperationKind) -> bool {
    matches!(kind, OperationKind::Commit | OperationKind::CommitAndPush | OperationKind::CommitAndSync)
}

/// Returns the commit that `operation` makes, for a refused commit message to be filled in again (GITBASE-043).
fn pending_commit_of(operation: &GitOperation) -> Option<PendingCommit> {
    match operation {
        GitOperation::Commit { message, scope } | GitOperation::Amend { message, scope } => {
            Some(PendingCommit { command: OperationCommand::from_commit_scope(*scope), message: message.clone() })
        }
        GitOperation::CommitAndPush { message, .. } => Some(PendingCommit { command: OperationCommand::CommitAndPush, message: message.clone() }),
        GitOperation::CommitAndSync { message, .. } => Some(PendingCommit { command: OperationCommand::CommitAndSync, message: message.clone() }),
        GitOperation::Stage { .. }
        | GitOperation::Unstage { .. }
        | GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::SetIdentity { .. }
        | GitOperation::UndoChanges { .. }
        | GitOperation::Ignore { .. }
        | GitOperation::DeleteFile { .. }
        | GitOperation::Fetch { .. }
        | GitOperation::Pull { .. }
        | GitOperation::Push { .. }
        | GitOperation::PushTags { .. }
        | GitOperation::ForcePush { .. }
        | GitOperation::Sync { .. }
        | GitOperation::AbortOperation { .. }
        | GitOperation::ContinueOperation { .. }
        | GitOperation::SkipCommit { .. }
        | GitOperation::ResolveConflict { .. }
        | GitOperation::AcceptMerge { .. }
        | GitOperation::AddRemote { .. }
        | GitOperation::EditRemote { .. }
        | GitOperation::RemoveRemote { .. }
        | GitOperation::DeleteRemoteBranch { .. }
        | GitOperation::Stash { .. }
        | GitOperation::ApplyStash { .. }
        | GitOperation::PopStash { .. }
        | GitOperation::DropStash { .. }
        | GitOperation::DropAllStashes
        | GitOperation::RestoreStash { .. }
        | GitOperation::Merge { .. }
        | GitOperation::Rebase { .. }
        | GitOperation::SwitchWithStash { .. }
        | GitOperation::CheckoutRemoteWithStash { .. }
        | GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. }
        | GitOperation::CheckoutCommit { .. }
        | GitOperation::RevertCommit { .. }
        | GitOperation::ResetBranch { .. }
        | GitOperation::CherryPickCommit { .. }
        | GitOperation::SquashCommits { .. }
        | GitOperation::NewTag { .. }
        | GitOperation::DeleteTag { .. }
        | GitOperation::PushTag { .. }
        | GitOperation::UnsetUpstream { .. }
        | GitOperation::AmendMessage { .. }
        | GitOperation::UndoBranchChange { .. } => None,
    }
}

/// Returns the remote and branch that `operation` pushes to, when it pushes (GITREMOTE-042).
fn push_target_of(operation: &GitOperation) -> Option<PushTarget> {
    match operation {
        GitOperation::Push { remote, branch, .. } | GitOperation::CommitAndPush { remote, branch, .. } => {
            Some(PushTarget { remote: remote.clone(), branch: branch.clone() })
        }
        GitOperation::Sync { push_remote, branch, .. } | GitOperation::CommitAndSync { push_remote, branch, .. } => {
            Some(PushTarget { remote: push_remote.clone(), branch: branch.clone() })
        }
        GitOperation::Stage { .. }
        | GitOperation::Unstage { .. }
        | GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::Commit { .. }
        | GitOperation::Amend { .. }
        | GitOperation::SetIdentity { .. }
        | GitOperation::UndoChanges { .. }
        | GitOperation::Ignore { .. }
        | GitOperation::DeleteFile { .. }
        | GitOperation::Fetch { .. }
        | GitOperation::Pull { .. }
        | GitOperation::PushTags { .. }
        | GitOperation::ForcePush { .. }
        | GitOperation::AbortOperation { .. }
        | GitOperation::ContinueOperation { .. }
        | GitOperation::SkipCommit { .. }
        | GitOperation::ResolveConflict { .. }
        | GitOperation::AcceptMerge { .. }
        | GitOperation::AddRemote { .. }
        | GitOperation::EditRemote { .. }
        | GitOperation::RemoveRemote { .. }
        | GitOperation::DeleteRemoteBranch { .. }
        | GitOperation::Stash { .. }
        | GitOperation::ApplyStash { .. }
        | GitOperation::PopStash { .. }
        | GitOperation::DropStash { .. }
        | GitOperation::DropAllStashes
        | GitOperation::RestoreStash { .. }
        | GitOperation::Merge { .. }
        | GitOperation::Rebase { .. }
        | GitOperation::SwitchWithStash { .. }
        | GitOperation::CheckoutRemoteWithStash { .. }
        | GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. }
        | GitOperation::CheckoutCommit { .. }
        | GitOperation::RevertCommit { .. }
        | GitOperation::ResetBranch { .. }
        | GitOperation::CherryPickCommit { .. }
        | GitOperation::SquashCommits { .. }
        | GitOperation::NewTag { .. }
        | GitOperation::DeleteTag { .. }
        | GitOperation::PushTag { .. }
        | GitOperation::UnsetUpstream { .. }
        | GitOperation::AmendMessage { .. }
        | GitOperation::UndoBranchChange { .. } => None,
    }
}

/// Returns whether Git's message `message` says that a push was refused because the branch on the server has commits that the checked-out branch does
/// not have (GITREMOTE-042).
fn is_refused_push(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "non-fast-forward",
        "fetch first",
        "tip of your current branch is behind",
        "remote contains work that you do not have",
        "updates were rejected because the remote contains work",
    ]
    .iter()
    .any(|hint| lower.contains(hint))
}

/// Returns the handler that runs `run` on `service`, which it does not keep alive.
pub(crate) fn handler(
    service: &Entity<GitService>,
    run: impl Fn(&mut GitService, &CommandArguments, &mut Context<'_, GitService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let service = service.downgrade();
    Rc::new(move |arguments, app| service.update(app, |this, context| run(this, arguments, context)).unwrap_or_else(|error| Err(error.to_string())))
}

/// Lets the command `id` run only while `check` finds nothing in the way on `service`, and makes its outcome say what is.
pub(crate) fn set_check(app: &mut App, id: CommandId, service: &Entity<GitService>, check: impl Fn(&GitService, &App) -> Result<(), String> + 'static) {
    let service = service.downgrade();
    let check: CommandRunCheck = Rc::new(move |check_app| {
        let checked = service.upgrade().ok_or("The Git service has ended.")?;
        check(checked.read(check_app), check_app)
    });
    let enablement = Rc::clone(&check);
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enablement_app| enablement(enablement_app).is_ok()));
    CommandDispatcher::set_run_check(app, id, check);
}

/// Checks that the one who answers now may let an operation go on that `origin` started and that only waits for its documents. It is past the point at which it
/// could be checked as an agent's own, so an agent cannot let a person's go on (GITBASE-098).
fn check_may_let_go_on(origin: CommandOrigin, app: &App) -> Result<(), String> {
    match (origin, CommandDispatcher::origin(app)) {
        (CommandOrigin::User | CommandOrigin::Rustide, CommandOrigin::Agent(_)) => {
            Err(agent_refusal("A person started the Git operation that would go on after this answer, so only the user can give it."))
        }
        (CommandOrigin::User | CommandOrigin::Rustide | CommandOrigin::Agent(_), _) => Ok(()),
    }
}

/// Returns on whose behalf what `wanted` says goes on now: that of whoever asked for it, or that of the agent that answers a person's question about it now, so
/// that an answer never lends an agent a person's rights (GITBASE-085, GITBASE-098).
fn responsible_origin(wanted: &WantedOperation, app: &App) -> CommandOrigin {
    match (wanted.origin, CommandDispatcher::origin(app)) {
        (CommandOrigin::User | CommandOrigin::Rustide, answering @ CommandOrigin::Agent(_)) => answering,
        (asking, _) => asking,
    }
}

/// Returns whether what `wanted` says goes on now on behalf of an agent.
fn is_for_agent(wanted: &WantedOperation, app: &App) -> bool {
    matches!(responsible_origin(wanted, app), CommandOrigin::Agent(_))
}

/// Returns whether what `wanted` says goes on now as an agent's answer to a person's question while agents may not run programs, so that it has to be known
/// first where the hooks lie (GITBASE-101).
fn needs_hooks_for_answer(wanted: &WantedOperation, app: &App) -> bool {
    is_for_agent(wanted, app) && !matches!(wanted.origin, CommandOrigin::Agent(_)) && !AgentPermissions::is_on(app, &RUN_PROGRAMS)
}

/// Returns the access to files of a person, who may use every file, whoever runs a command now.
fn access_of_everybody(app: &mut App) -> FileAccess {
    CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| FileAccess::now(user_app))
}

/// Returns the value of `name` in `arguments`, trimmed, when it is given and not empty.
fn argument_value<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Option<&'arguments str> {
    arguments.get(name).map(str::trim).filter(|value| !value.is_empty())
}

/// Returns `arguments` with the argument `name` replaced by `value`.
fn replacing_argument(arguments: &CommandArguments, name: &str, value: &str) -> CommandArguments {
    arguments
        .names()
        .map(|known| (known.to_owned(), if known == name { value.to_owned() } else { arguments.get(known).unwrap_or_default().to_owned() }))
        .collect()
}

/// Follows the folders that arrive in `wanted_folders` with `folder_watch`, or with a new watch, and tells `service` about changes that matter.
async fn follow_changes(
    service: WeakEntity<GitService>,
    folder_watch: Option<(FolderWatch, FolderWatchEvents)>,
    wanted_folders: Receiver<Vec<PathBuf>>,
    context: &mut AsyncApp,
) {
    let started = match folder_watch {
        Some(watch) => Ok(watch),
        None => context.background_spawn(async { FolderWatch::start() }).await,
    };
    let (watch, mut events) = match started {
        Ok(watch) => watch,
        Err(error) => {
            tracing::warn!(%error, "what other programs change in the repository shows only when Rustide's window becomes active");
            return;
        }
    };
    let _watching = context.background_spawn(watch_folders(watch, wanted_folders));
    while let Some(event) = events.next().await {
        context.update(|app| ConventionFileChanges::report_event(app, &event));
        let Ok(state) = service.read_with(context, |this, _| Arc::clone(&this.state)) else { return };
        let is_change = context.background_spawn(async move { state.is_changed_by(&event) }).await;
        if is_change && service.update(context, GitService::note_change).is_err() {
            return;
        }
    }
}

/// Makes `watch` follow the folders that arrived last in `wanted_folders`, as long as there can be more. This can take long in a large folder.
async fn watch_folders(mut watch: FolderWatch, wanted_folders: Receiver<Vec<PathBuf>>) {
    let mut refused: Vec<PathBuf> = Vec::new();
    while let Ok(arrived) = wanted_folders.recv().await {
        let mut folders = arrived;
        while let Ok(later) = wanted_folders.try_recv() {
            folders = later;
        }
        let followed: Vec<PathBuf> = watch.folders().into_iter().map(|(folder, _)| folder).collect();
        for folder in folders.iter().filter(|folder| !followed.contains(folder)) {
            match watch.watch(folder, FolderDepth::WithSubfolders) {
                Ok(()) => refused.retain(|other| other != folder),
                Err(error) => {
                    // It is tried again after each read, but the log says so only once.
                    if !refused.contains(folder) {
                        tracing::warn!(%error, "what other programs change in this folder shows only when Rustide's window becomes active");
                        refused.push(folder.clone());
                    }
                }
            }
        }
        // This comes last, so that a folder inside another one always has something that watches it.
        for folder in followed.iter().filter(|folder| !folders.contains(folder)) {
            watch.unwatch(folder);
        }
    }
}

/// Returns the GitHub picture address of the author with `email` by asking GitHub's commit API about `candidates` from newest to oldest until one answers
/// with a picture for the address (GITHISTORY-035).
fn github_avatar_url(downloader: &dyn AuthorImageDownloader, repository: &GithubRepository, candidates: &[String], email: &str) -> Option<String> {
    candidates.iter().find_map(|sha| {
        let url = github_commit_url(repository, sha)?;
        let body = downloader.download(&url).ok()?;
        avatar_url_from_commit(&body, email)
    })
}

#[cfg(test)]
#[path = "../tests/unit/git_service.rs"]
mod tests;
