//! The errors of this crate.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use rustide_commands::CommandError;
use rustide_workspace::{DebugSessionError, FailureReason, FileEditsError, NewItemNameError};

use crate::{DockTarget, QuestionId, global_action_plan::name_of};

/// How many files that could not be put back a message names at most.
const MAXIMUM_NAMED_COUNT: usize = 10;

/// Why a debugging session did not begin, or did not do what it was asked. Those that speak of a session name its state by the word that the state
/// `debug.session` has for it (DEBUGRUN-075).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DebugServiceError {
    /// There is no debugging session.
    #[error("there is no debugging session: the debugging session is stopped")]
    NoSession,
    /// There is a debugging session already, and there is one at a time.
    #[error("there is a debugging session already: the debugging session is {state}")]
    SessionExists {
        /// The word for the state of the session that there is.
        state: &'static str,
    },
    /// The debugger of a debugging session is being started, and there is one session at a time.
    #[error("the debugger of a debugging session is being started")]
    DebuggerStarting,
    /// No debugged program has the process that was named (DEBUGRUN-163).
    #[error("no debugged program has the process number {process_id}")]
    NoSuchProgram {
        /// The number of the process.
        process_id: u32,
    },
    /// The program is not paused, or the paused thread has no such call among those that the debugger listed.
    #[error("there is no such call: only a paused program has calls to choose from")]
    NoSuchFrame,
    /// The program is paused, and the debugger has not listed the calls of its thread, so there is none to work in.
    #[error("the debugger has not listed the calls of the paused program")]
    CallsNotListed,
    /// The program has run on since it was paused in the call that was asked for, so that call is not there any more (IMMEDIATE-038).
    #[error("the program has run on from where it was paused")]
    PauseOver,
    /// The debugger knows no source file of the call, so there is nothing to show of it (DEBUGRUN-113).
    #[error("the debugger knows no source of this call")]
    FrameWithoutSource,
    /// The session is not in a state in which it does what was asked.
    #[error(transparent)]
    Session(#[from] DebugSessionError),
}

/// Why the statement of a call is nowhere in the text of an open document. The messages are sentences, since the user reads them as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PausePlaceError {
    /// The debugger has not listed the calls yet.
    #[error("The debugger has not told yet where the program has paused.")]
    NoCall,
    /// The debugger knows no source of the call.
    #[error("The debugger knows no source of the current call, so it is not known which names there are.")]
    NoSource,
    /// The source file is not open.
    #[error("The source file of the current call is not open, so it is not known which names there are.")]
    NotOpen,
    /// The source file is open and was not read yet.
    #[error("The source file of the current call is still being read.")]
    StillRead,
    /// The text has fewer lines than the debugger tells.
    #[error("The source file of the current call does not have the line that the debugger tells.")]
    NoSuchLine,
    /// Nothing is left of the statement in the text (EXPREAD-027).
    #[error("The statement that the program is paused at is not in the text any more, so it is not known which names there are.")]
    Deleted,
}

/// Why a dialog was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DialogError {
    /// The options window is open, which an agent's dialog must not cover (OPTIONS-005).
    #[error("the Options window is open; the user has to close it first")]
    OptionsWindowOpen,
}

/// Why a docking layout change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DockingError {
    /// No tool window with this identifier is in the layout or registered.
    #[error("no tool window is called {id}")]
    UnknownToolWindow {
        /// The identifier.
        id: String,
    },
    /// No tab group has this number.
    #[error("no tab group has the number {group}")]
    UnknownGroup {
        /// The group's number.
        group: u32,
    },
    /// The tool window floats, so it cannot be auto-hidden (DOCK-010: a floating window has no pin).
    #[error("the tool window {id} is floating and cannot be auto-hidden")]
    NotDocked {
        /// The tool window's identifier.
        id: String,
    },
    /// The tool window does not float, so there is no floating window to move (DOCK-070).
    #[error("the tool window {id} does not float")]
    NotFloating {
        /// The tool window's identifier.
        id: String,
    },
    /// Floating tool windows have windows of their own, which the user moves with what the desktop has for it (DOCK-070).
    #[error("the floating tool window {id} is a window of the desktop, which only the desktop can move here")]
    InOwnWindow {
        /// The tool window's identifier.
        id: String,
    },
    /// Floating tool windows are windows of the desktop anyway, so there are no panels to make windows of, or windows to make panels of (DOCK-071).
    #[error("floating tool windows are windows of the desktop here, and never panels inside the main window")]
    NoPanels,
    /// The panel of the tool window was made a window of the desktop before (DOCK-071).
    #[error("the tool window {id} is a window of the desktop already")]
    AlreadyInOwnWindow {
        /// The tool window's identifier.
        id: String,
    },
    /// The tool window is in the main window, docked or as a panel, so it cannot return there (DOCK-071).
    #[error("the tool window {id} has no window of its own")]
    NotInOwnWindow {
        /// The tool window's identifier.
        id: String,
    },
    /// A dock target written as text cannot be read.
    #[error(
        "{text} is not a dock target; write edge:<side>, group:<number>:center, group:<number>:inside:<side>, group:<number>:outside:<side>, documents:center, documents:inside:<side> or documents:outside:<side>"
    )]
    InvalidTarget {
        /// The text.
        text: String,
    },
    /// Docking to this target does not exist yet (DOCK-056).
    #[error("{} is not available in Rustide yet.", .target.what_a_drop_does())]
    TargetNotImplemented {
        /// The target.
        target: DockTarget,
    },
    /// A split path does not lead to a split with a child after the given index.
    #[error("there is no splitter {index} in the split at {path}")]
    UnknownSplitter {
        /// The split's path, child indexes from the root separated by `/`.
        path: String,
        /// The index of the child before the splitter.
        index: usize,
    },
    /// No auto-hidden tool window is slid out, so there is none to resize (DOCK-060).
    #[error("no auto-hidden tool window is slid into view")]
    NoSlidOutWindow,
}

/// Why a number is no limit for the width of a document tab (DOCWELL-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a document tab cannot be limited to {width} pixels; write a whole number from {smallest} to {largest}")]
pub(crate) struct TabWidthError {
    /// The number.
    pub(crate) width: u16,
    /// The smallest limit there is.
    pub(crate) smallest: u16,
    /// The largest limit there is.
    pub(crate) largest: u16,
}

/// Why a document well change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    /// No document with this path is open.
    #[error("no open document has the path {path}")]
    NotOpen {
        /// The path.
        path: String,
    },
    /// The command acts on the active document, and no document is open.
    #[error("no document is open")]
    NoDocument,
    /// The command moves a tab of the document well, and the document floats.
    #[error("{path} has no tab in the document well, because it floats in a window of its own")]
    Floats {
        /// The path.
        path: String,
    },
    /// The command parts a group of documents, and this one is alone in its group (DOCWELL-081).
    #[error("{path} is the only tab of its document group, which cannot be parted")]
    OnlyTabOfGroup {
        /// The path.
        path: String,
    },
    /// The command adds a group of documents beside others that stand one above the other, or below others that stand side by side (DOCWELL-077).
    #[error("the document groups stand in the other direction, and all of them stand in the same one")]
    GroupsStandOtherWay,
    /// The command moves tabs to the next or the previous group of documents, and there is none (DOCWELL-082).
    #[error("there is no document group in that direction")]
    NoNeighborGroup,
    /// The command acts on the preview, and no document is one.
    #[error("no document is open as a preview")]
    NoPreview,
    /// No registered document editor can open the file.
    #[error("no editor in Rustide can open {path} yet")]
    NoEditor {
        /// The file's path.
        path: String,
    },
    /// A tab cannot move to this index: there are not that many tabs.
    #[error("tab index {index} is past the last tab; {count} documents are open")]
    TabIndexOutOfRange {
        /// The rejected index.
        index: usize,
        /// How many documents are open.
        count: usize,
    },
}

/// Why a change of several files was made in none of them (RENAME-032, RENAME-033, QUICKACT-028).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileChangesError {
    /// An agent wants the change that may not use one of the files (QUICKACT-030).
    #[error("{refusal}")]
    Refused {
        /// The sentence that the agent gets, which names no file.
        refusal: String,
    },
    /// The answer that says what to change cannot be used as a whole. The log has the reason.
    #[error(transparent)]
    Unusable(#[from] FileEditsError),
    /// More files would be opened than one change may open.
    #[error("the change would open {count} files")]
    TooManyToOpen {
        /// How many files would be opened.
        count: usize,
    },
    /// A file stands in the way.
    #[error("'{}' {reason}", name_of(.path))]
    File {
        /// The file.
        path: PathBuf,
        /// Why, as the end of a sentence that begins with the name of the file.
        reason: String,
    },
    /// A file has another text than the one that the change was worked out for, so that it has to be worked out again (FILEOP-095).
    #[error("'{}' has changed meanwhile", name_of(.path))]
    Outdated {
        /// The file.
        path: PathBuf,
    },
    /// The file that belongs to the change cannot get its new name.
    #[error(transparent)]
    Rename(#[from] FileRenameError),
    /// The change was stopped after files had been written on disk, and some of these could not be put back.
    #[error("{cause}; {}", not_put_back(.left))]
    NotPutBack {
        /// Why the change was stopped.
        cause: Box<Self>,
        /// The files that could not be put back, each with the reason. Their texts are whatever they hold now: the change, or what another program has
        /// written.
        left: Vec<LeftFile>,
    },
    /// There is no window that documents could be opened in.
    #[error("no document well is open")]
    NoDocumentWell,
    /// Nobody waited for the change any more, or Rustide ends.
    #[error("the change was given up")]
    GivenUp,
}

/// Why a file or folder was not deleted (FILEOP-053, FILEOP-180). The texts follow "because".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeletionError {
    /// Something else is there than when the question was asked, or it was changed since.
    #[error("it has changed since the question")]
    Changed,
    /// Its document has unsaved edits that the question did not name.
    #[error("it has unsaved edits by now")]
    Unsaved,
    /// The recycle bin does not take it, although there seemed to be one. It can only be deleted for good, which has to be asked first.
    #[error("{reason}")]
    NotTaken {
        /// Why the bin does not take it.
        reason: String,
    },
    /// Whoever wanted it is gone or may not delete any more.
    #[error("the permission was taken away")]
    NotAllowed,
    /// This is a project file: the entries of what could not be deleted were taken out of it, and could not be put back. The log has the reason.
    #[error("the entries of what was not deleted could not be put back into it")]
    EntriesLost,
    /// The operating system could not do it.
    #[error("{reason}")]
    Failed {
        /// Why.
        reason: FailureReason,
    },
}

/// Why a file or folder was not copied or moved as it should be (FILEOP-122, FILEOP-125, FILEOP-180). The texts follow "because".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransferError {
    /// Something else is there than when Rustide looked at it.
    #[error("it has changed meanwhile")]
    Changed,
    /// Something is at the place that it goes to, and nobody has agreed to replace that.
    #[error("something has its name there already")]
    AlreadyExists,
    /// The document of the file that it replaces has unsaved edits that the question did not name.
    #[error("the file that it replaces has unsaved edits by now")]
    Unsaved,
    /// It is a link on the disk. Links are not followed (FILEOP-124).
    #[error("it is a link, which Rustide does not follow")]
    Link,
    /// The file that it replaces could not be deleted.
    #[error("the file that it replaces could not be deleted: {0}")]
    NotReplaced(DeletionError),
    /// The copy has other bytes than the original.
    #[error("the copy was not the same as the original")]
    Different,
    /// The document of the file cannot go along.
    #[error(transparent)]
    Document(#[from] FileRenameError),
    /// The copy is complete, but the original on the other drive is still there.
    #[error("it was copied, but the original could not be deleted: {reason}")]
    OriginalLeft {
        /// Why.
        reason: String,
    },
    /// The file neither got to its place nor back to where it was.
    #[error("it lies beside its new place as {name} now")]
    Beside {
        /// The name that it has there.
        name: String,
    },
    /// This is a project file, which does not name what has come, or still names what has gone. The log has the reason.
    #[error("the entries of the copied or moved files could not be written into it")]
    EntriesLost,
    /// The operating system could not do it.
    #[error("{reason}")]
    Failed {
        /// Why.
        reason: FailureReason,
    },
}

impl TransferError {
    /// Returns whether the file has come to its new place all the same.
    pub const fn has_arrived(&self) -> bool {
        matches!(self, Self::OriginalLeft { .. })
    }

    /// Returns whether another program may just be using the file, so that it is worth trying again (FILEOP-181).
    pub(crate) const fn is_in_use(&self) -> bool {
        matches!(
            self,
            Self::Failed { reason: FailureReason::InUse | FailureReason::InUseOrNoPermission }
                | Self::NotReplaced(DeletionError::Failed { reason: FailureReason::InUse | FailureReason::InUseOrNoPermission })
        )
    }
}

/// Why a file does not get another name (RENAME-037).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileRenameError {
    /// A file or folder has the name already. It was not touched.
    #[error("'{}' already exists", name_of(.path))]
    AlreadyExists {
        /// What has the name.
        path: PathBuf,
    },
    /// No file may have such a name (FILEOP-075).
    #[error("'{name}' cannot be the name of a file: {}", .error.to_string().trim_end_matches('.'))]
    Name {
        /// The name.
        name: String,
        /// What is wrong with it.
        error: NewItemNameError,
    },
    /// The new path is not in the folder of the file.
    #[error("'{}' is not in the folder of the file", name_of(.path))]
    OtherFolder {
        /// The new path.
        path: PathBuf,
    },
    /// What has the path is a link.
    #[error("'{}' is a link", name_of(.path))]
    Link {
        /// The link.
        path: PathBuf,
    },
    /// The file is not there.
    #[error("'{}' is not there any more", name_of(.path))]
    Missing {
        /// The file.
        path: PathBuf,
    },
    /// What has the path is no file.
    #[error("'{}' is not a file", name_of(.path))]
    NoFile {
        /// What has the path.
        path: PathBuf,
    },
    /// What has the path is no folder.
    #[error("'{}' is not a folder", name_of(.path))]
    NoFolder {
        /// What has the path.
        path: PathBuf,
    },
    /// A document stands in the way: the one of the file cannot go along, or another one has the new name.
    #[error("'{}' {reason}", name_of(.path))]
    Document {
        /// The document's file.
        path: PathBuf,
        /// Why, as the end of a sentence that begins with the name of the file.
        reason: &'static str,
    },
    /// The operating system could not rename the file or folder, such as because another program holds it.
    #[error("'{}' cannot be renamed: {reason}", name_of(.path))]
    Failed {
        /// The file or folder.
        path: PathBuf,
        /// Why, in our words (FILEOP-180).
        reason: FailureReason,
    },
}

impl FileRenameError {
    /// Returns the path of the file that the message names, which an agent may read only when it may use the file. There is none for a name that no file may
    /// have.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Name { .. } => None,
            Self::AlreadyExists { path }
            | Self::OtherFolder { path }
            | Self::Link { path }
            | Self::Missing { path }
            | Self::NoFile { path }
            | Self::NoFolder { path }
            | Self::Document { path, .. }
            | Self::Failed { path, .. } => Some(path),
        }
    }
}

/// A file that a change of several files has written and could not put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftFile {
    /// The file.
    pub path: PathBuf,
    /// Why, as a fragment.
    pub reason: String,
}

/// Returns the words that name the files `left`, or the first of them when there are many.
fn not_put_back(left: &[LeftFile]) -> String {
    let named: Vec<String> = left.iter().take(MAXIMUM_NAMED_COUNT).map(|file| format!("'{}' ({})", name_of(&file.path), file.reason)).collect();
    let others = match left.len().saturating_sub(named.len()) {
        0 => String::new(),
        count => format!(" and {count} more"),
    };
    format!("these files could not be put back: {}{others}", named.join(", "))
}

/// Why a kind of question cannot be registered, a question is not asked, or an answer does not reach one.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionError {
    /// A kind with this identifier is already registered.
    #[error("a kind of question with the id {kind} is already registered")]
    DuplicateKind {
        /// The kind's identifier.
        kind: &'static str,
    },
    /// The kind, or the question, names an answer twice.
    #[error("the question {kind} names the answer {answer} twice")]
    DuplicateAnswer {
        /// The kind's identifier.
        kind: &'static str,
        /// The answer's identifier.
        answer: &'static str,
    },
    /// The kind does not have exactly one default answer (QUESTION-020).
    #[error("the question {kind} needs exactly one default answer, not {count}")]
    NotOneDefault {
        /// The kind's identifier.
        kind: &'static str,
        /// How many it has.
        count: usize,
    },
    /// The kind does not have exactly one way out (QUESTION-021).
    #[error("the question {kind} needs exactly one answer that is the way out, not {count}")]
    NotOneWayOut {
        /// The kind's identifier.
        kind: &'static str,
        /// How many it has.
        count: usize,
    },
    /// The way out is not the last answer, so its button would not stand last (QUESTION-014).
    #[error("the way out of the question {kind} has to be its last answer")]
    WayOutNotLast {
        /// The kind's identifier.
        kind: &'static str,
    },
    /// The default answer needs a permission of losing something (QUESTION-020).
    #[error("the default answer of the question {kind} must not need the permission {permission}, since it would lose something")]
    UnsafeDefault {
        /// The kind's identifier.
        kind: &'static str,
        /// The permission's name.
        permission: &'static str,
    },
    /// The way out needs a permission (QUESTION-062).
    #[error("the way out of the question {kind} must not need the permission {permission}, since it changes nothing")]
    WayOutNeedsPermission {
        /// The kind's identifier.
        kind: &'static str,
        /// The permission's name.
        permission: &'static str,
    },
    /// A kind has too few answers, or a question too few or too many (QUESTION-014).
    #[error("a question has two to four answers; {kind} has {count}")]
    AnswerCount {
        /// The kind's identifier.
        kind: &'static str,
        /// How many it has.
        count: usize,
    },
    /// The question is of a kind that is not registered.
    #[error("no kind of question has the id {kind}")]
    UnknownKind {
        /// The kind's identifier.
        kind: &'static str,
    },
    /// The answer is not one of the kind's, or the question leaves it out.
    #[error("{answer} is not an answer to the question {kind}")]
    UnknownAnswer {
        /// The kind's identifier.
        kind: &'static str,
        /// The rejected answer.
        answer: String,
    },
    /// The question leaves out its default or its way out.
    #[error("the question {kind} must not leave out the answer {answer}")]
    MissingAnswer {
        /// The kind's identifier.
        kind: &'static str,
        /// The answer's identifier.
        answer: &'static str,
    },
    /// Another question is open, and there are never two (QUESTION-036).
    #[error("question {question} is open, \"{title}\"; it has to be answered first")]
    AlreadyOpen {
        /// The number of the open question.
        question: QuestionId,
        /// Its title.
        title: String,
    },
    /// The options window is open, which an agent's question must not cover (OPTIONS-005).
    #[error("the Options window is open; the user has to close it first")]
    OptionsWindowOpen,
    /// Rustide is exiting, so nobody could answer any more.
    #[error("Rustide is exiting and asks nothing more")]
    Exiting,
    /// An answer was given while no question was open.
    #[error("no question is open")]
    NotOpen,
    /// An answer was given to another question than the open one (QUESTION-061).
    #[error("question {question} is not open; the open question is {open}")]
    OtherOpen {
        /// The number the answer was for, as it was written.
        question: String,
        /// The number of the open question.
        open: QuestionId,
    },
    /// The feature that asked refused the answer, and the question stays open (QUESTION-070).
    #[error("{reason}")]
    AnswerRefused {
        /// The feature's reason, which is shown as it is.
        reason: String,
    },
    /// The feature took its question back while it was asked about the answer (QUESTION-070).
    #[error("question {question} is no longer open")]
    NoLongerOpen {
        /// The number of the question that the answer was for.
        question: QuestionId,
    },
}

/// Why a feature could not register what it adds to the shell, and the contract of the function in which it does that.
///
/// Every feature has one such function, `register_<feature>(app, services...) -> Result<(), RegistrationError>`, named after the feature. It gets the services
/// the feature needs and registers everything the feature brings: commands, states, tool windows, document editors, groups of menu rows, toolbar buttons and
/// status bar items, and what has to be finished before Rustide ends ([`crate::ExitWork`]). Adding the feature to an application is one call; without that
/// call, nothing of the feature is left and the rest keeps working.
///
/// When the function is called, a feature may rely on this:
///
/// - The shell's commands and states, the docking commands, the theme and the services it is given are there.
/// - A command that the shell lists as a placeholder ([`crate::CommandDispatcher::register_placeholder`]) gives way to the feature's command of the same id, in
///   every menu that lists it.
/// - It is called once, and the shortcuts are bound and the main window opens after every feature is registered.
///
/// It must not rely on this:
///
/// - That another feature is registered, or registers before or after it. A menu row may name a command, and a menu group a submenu, that another feature
///   brings.
/// - That there is a window, or ever will be one: headless, none opens.
/// - That a solution or a document is open.
///
/// After an error, what was registered before it stays registered. Two registrations under one id are a mistake in the program, so the application does not
/// start.
///
/// # Examples
///
/// ```
/// use std::rc::Rc;
///
/// use gpui::App;
/// use rustide_commands::{Command, CommandId, MenuItem};
/// use rustide_user_interface::{
///     CommandDispatcher, GroupPlace, MenuGroup, RegistrationError, StatusBarGroup, StatusBarItem,
///     StatusBarSide, StatusMessage, register_menu_group, register_status_bar_group,
/// };
///
/// /// Analyze > Greet.
/// const GREET: CommandId = CommandId::new("greeting.greet");
///
/// /// Registers the greeting feature.
/// pub fn register_greeting(app: &mut App) -> Result<(), RegistrationError> {
///     let greet = Command::new(GREET, "Greet").with_shortcut("Ctrl+Alt+Shift+G");
///     CommandDispatcher::register(
///         app,
///         greet,
///         Some(Rc::new(|_, handler_app| {
///             StatusMessage::set(handler_app, "Hello");
///             Ok(())
///         })),
///     )?;
///     let place = GroupPlace::new(100);
///     register_menu_group(
///         app,
///         MenuGroup {
///             id: "greeting.greet",
///             menu: &["Analyze"],
///             place,
///             items: vec![MenuItem::Command(GREET)],
///         },
///     )?;
///     let items = Rc::new(|_: &App| vec![StatusBarItem::new("Greeter").with_command(GREET)]);
///     register_status_bar_group(
///         app,
///         StatusBarGroup { id: "greeting.greet", side: StatusBarSide::Right, place, items },
///     )
/// }
///
/// let context = gpui::TestAppContext::single();
/// assert_eq!(context.update(register_greeting), Ok(()));
/// assert!(context.read(|app| CommandDispatcher::is_implemented(app, GREET)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationError {
    /// A command could not be registered.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// A kind of question could not be registered.
    #[error(transparent)]
    Question(#[from] QuestionError),
    /// A state with this identifier is already registered.
    #[error("a state with the id {id} is already registered")]
    DuplicateState {
        /// The identifier.
        id: &'static str,
    },
    /// A group of the same kind with this identifier is already registered.
    #[error("a group with the id {id} is already registered")]
    DuplicateGroup {
        /// The identifier.
        id: &'static str,
    },
    /// A feature has registered already what the pointer does in the margin of the text editor.
    #[error("the margin of the text editor belongs to another feature already")]
    IndicatorMarginTaken,
    /// A feature has registered already what starts the startup item to a place in the source.
    #[error("starting a program to a place belongs to another feature already")]
    PlaceStarterTaken,
    /// A feature has registered already the button beside the statement under the pointer.
    #[error("the button beside a statement belongs to another feature already")]
    StatementButtonTaken,
    /// A feature has registered already the values at the pointer.
    #[error("the values at the pointer belong to another feature already")]
    PointedValuesTaken,
    /// A feature has registered already parts of the line of the reference hints.
    #[error("the parts of the reference hints belong to another feature already")]
    HintPartsTaken,
    /// An overlay of the main window with this identifier is already registered.
    #[error("an overlay with the id {id} is already registered")]
    DuplicateOverlay {
        /// The identifier.
        id: &'static str,
    },
    /// A Solution Explorer provider with this identifier is already registered.
    #[error("a Solution Explorer provider with the id {id} is already registered")]
    DuplicateProvider {
        /// The identifier.
        id: &'static str,
    },
    /// An output with this name is already registered.
    #[error("an output named {name} is already registered")]
    DuplicateOutput {
        /// The name.
        name: &'static str,
    },
    /// The Error List has a source with this name already.
    #[error("the Error List already has a source named {name}")]
    DuplicateErrorListSource {
        /// The name.
        name: &'static str,
    },
    /// A window with this name takes part already in what comes back with a solution.
    #[error("a window named {name} is already remembered with the solution")]
    DuplicateRememberedWindow {
        /// The name.
        name: &'static str,
    },
    /// A setting with this name is already registered.
    #[error("a setting named {name} is already registered")]
    DuplicateSetting {
        /// The name.
        name: &'static str,
    },
    /// A page of the options window names a setting that is not registered (OPTIONS-071).
    #[error("no setting named {name} is registered")]
    UnknownSetting {
        /// The name.
        name: &'static str,
    },
    /// A page of the options window shows a setting with a control that does not fit its values, such as a box for a number for one that is on or off, or a
    /// list that does not name exactly the values of the setting (OPTENV-024).
    #[error("the control of the setting {name} on a page of the options window does not fit its values")]
    UnfitControl {
        /// The name.
        name: &'static str,
    },
    /// A page of the options window shows a setting that decides what AI agents may do (MCPOPTIONS-051).
    #[error("only Rustide's own section MCP can show the setting {name}")]
    ProtectedSetting {
        /// The name.
        name: &'static str,
    },
    /// A page with contents is already registered for this entry of the options window (OPTIONS-071).
    #[error("the options window already has a page with the id {id}")]
    DuplicateOptionsPage {
        /// The identifier of the entry.
        id: &'static str,
    },
    /// Something to finish before Rustide ends is already registered with this name.
    #[error("what {name} has to finish before Rustide ends is already registered")]
    DuplicateExitWork {
        /// The name.
        name: &'static str,
    },
    /// A feature wants more time to finish than any gets (EXITING-011).
    #[error("{name} cannot have {limit:?} to finish before Rustide ends; ten seconds is the most")]
    ExitLimitTooLong {
        /// The feature's name.
        name: &'static str,
        /// The rejected limit.
        limit: Duration,
    },
    /// The menu strip has no menu with this title.
    #[error("the menu strip has no menu titled `{menu}`")]
    UnknownMenu {
        /// The title; empty when the path names no menu at all.
        menu: &'static str,
    },
    /// A feature already gives the submenu with this label its rows.
    #[error("the submenu {label} already gets its rows from a feature")]
    DuplicateSubmenu {
        /// The label of the submenu.
        label: &'static str,
    },
}
