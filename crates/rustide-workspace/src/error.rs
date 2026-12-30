//! The [`WorkspaceError`], [`SolutionFileEditError`], [`ProjectAdditionError`], [`HostMessageError`], [`TextFileError`], [`FileEditsError`],
//! [`ConfigurationFileError`], [`SettingsFileError`], [`WindowLayoutFileError`], [`RecentSolutionsFileError`], [`ProjectChoicesFileError`],
//! [`BreakpointsFileError`], [`SharedBreakpointsFileError`],
//! [`BreakpointSettingsError`], [`SolutionStateError`], [`NewItemNameError`], [`FileOperationError`], [`ProjectReferencesError`],
//! [`PackageReferencesError`], [`LaunchSettingsError`], [`LimitedReadError`], [`DebugSessionError`], [`MemorySnapshotError`], [`SnapshotDumpError`],
//! [`MemorySessionError`], [`UnfollowedError`] and [`MemoryQueryError`] types.

use std::{
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use rustide_debug_adapter::DebuggedThreadId;
use rustide_host_protocol::{PROTOCOL_VERSION, ProtocolError};
use rustide_text::TextError;

use crate::{DebugSessionState, EvaluationRefusal, FailureReason};

/// Why opening or loading a solution failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    /// The solution file could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    SolutionFileUnreadable {
        /// The solution file.
        path: PathBuf,
        /// What the operating system reported.
        reason: String,
    },
    /// The solution file is not a valid `.sln` or `.slnx` file.
    #[error("{path:?} is not a valid solution file: {reason}")]
    SolutionFileInvalid {
        /// The solution file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The file is neither a `.sln` nor a `.slnx` file.
    #[error("{path:?} is not a solution file")]
    UnsupportedSolutionFormat {
        /// The file.
        path: PathBuf,
    },
    /// The language host could not be started.
    #[error("the language host could not be started: {reason}")]
    HostStartFailed {
        /// What went wrong.
        reason: String,
    },
    /// The language host broke the protocol, exited, or reported a failure for the whole request.
    #[error("the language host failed: {reason}")]
    HostFailed {
        /// What went wrong, with the host's own message where it gave one.
        reason: String,
    },
    /// The projects may not be evaluated by whoever is behind it (MCPOPTIONS-066).
    #[error(transparent)]
    NotCleared(#[from] EvaluationRefusal),
}

impl From<HostMessageError> for WorkspaceError {
    fn from(error: HostMessageError) -> Self {
        Self::HostFailed { reason: error.to_string() }
    }
}

/// Why the text of a solution file cannot be changed. The texts continue a sentence that names the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolutionFileEditError {
    /// A section of a `.sln` file does not end.
    #[error("the section {header} has no end.")]
    SectionWithoutEnd {
        /// The name of the section.
        header: &'static str,
    },
    /// The text is no solution file, so that nothing in it can be told for certain.
    #[error("it is no valid solution file: {reason}.")]
    Invalid {
        /// What is wrong with it.
        reason: String,
    },
    /// The changed text does not have everything that the old one has, or does not say what it is to say.
    #[error("it is written in a way in which something else in it would be lost.")]
    WouldLose,
}

/// Why a project cannot be added to a solution file. The texts are the ones the user sees (NEWPROJ-051).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectAdditionError {
    /// The solution has the project already.
    #[error("{name} is in the solution already.")]
    AlreadyThere {
        /// The name of the project.
        name: String,
    },
    /// Another project of the solution has the same name.
    #[error("Another project named {name} is in the solution already.")]
    SameName {
        /// The name.
        name: String,
    },
    /// The file is no project, or of a kind that Rustide does not know.
    #[error("{file} is not a project that can be added to a solution.")]
    UnknownKind {
        /// The name of the file.
        file: String,
    },
    /// The path has something that no solution file can hold.
    #[error("The path of {file} cannot be written into a solution file.")]
    UnwritablePath {
        /// The name of the file.
        file: String,
    },
    /// The solution has no such solution folder.
    #[error("The solution has no solution folder {folder}.")]
    NoSuchFolder {
        /// The names of the folders from the top, with slashes between them.
        folder: String,
    },
    /// The solution file makes no sense, or something that is needed to change it is missing.
    #[error("The solution file cannot be changed: {reason}")]
    Unusable {
        /// What is wrong, as the end of the sentence.
        reason: String,
    },
    /// A part of the solution file has no end.
    #[error("The solution file cannot be changed: {0}")]
    Broken(#[from] SolutionFileEditError),
}

/// Why there is no snapshot of the memory of a program, or a step on one gave no result. The messages can be shown to the user (MEMPROF-039).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemorySnapshotError {
    /// The program ended before it had told everything.
    #[error("the program ended before it had told all of its objects")]
    ProgramEnded,
    /// The runtime of the program did not tell its objects.
    #[error("{error}")]
    NotTold {
        /// What went wrong.
        #[from]
        error: rustide_process_diagnostics::HeapSnapshotError,
    },
    /// What the runtime has told contradicts itself or is too much.
    #[error("what the program told of its objects cannot be used: {error}")]
    Unusable {
        /// What is wrong with it.
        error: rustide_heap_snapshot::HeapSnapshotError,
    },
    /// The operating system did not give memory that was needed, although so much was free before or nobody had looked (MEMPROF-125).
    #[error("the operating system did not give the memory that this needs: {} MB more", bytes.div_ceil(1024 * 1024))]
    MemoryRefused {
        /// How many bytes were asked for.
        bytes: u64,
    },
    /// All kept snapshots would have too many objects or references (MEMPROF-124).
    #[error("all snapshots together can have {maximum_objects} objects and {maximum_references} references; delete one that is no longer needed and try again")]
    TooManyTogether {
        /// How many objects they can have.
        maximum_objects: u64,
        /// How many references they can have.
        maximum_references: u64,
    },
    /// Too little memory is free (MEMPROF-125).
    #[error("too little memory is free: {} MB more are needed", missing.div_ceil(1024 * 1024))]
    NotEnoughMemory {
        /// How many bytes are missing.
        missing: u64,
    },
    /// The file of the snapshot cannot be read or written.
    #[error("{error}")]
    File {
        /// What is wrong with it.
        #[from]
        error: SnapshotFileError,
    },
    /// The dump of the program cannot be made or read.
    #[error("{error}")]
    Dump {
        /// What went wrong.
        #[from]
        error: SnapshotDumpError,
    },
    /// The folder for the file with what the runtime tells could not be created.
    #[error("no folder for the snapshot can be created among the temporary files: {reason}")]
    NoFolder {
        /// What the operating system reported.
        reason: String,
    },
}

impl From<rustide_heap_snapshot::HeapSnapshotError> for MemorySnapshotError {
    fn from(error: rustide_heap_snapshot::HeapSnapshotError) -> Self {
        if let rustide_heap_snapshot::HeapSnapshotError::OutOfMemory { bytes } = error { Self::MemoryRefused { bytes } } else { Self::Unusable { error } }
    }
}

/// Why there is no snapshot from a dump (MEMPROF-104, MEMPROF-106, MEMPROF-114, MEMPROF-124). The messages can be shown to the user. None has anything of the
/// memory of the program.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SnapshotDumpError {
    /// The process that reads dumps cannot be started, or does not take the request.
    #[error("the program that reads dumps cannot be started: {reason}")]
    ReaderNotStarted {
        /// What went wrong.
        reason: String,
    },
    /// The process that reads dumps ended without an answer.
    #[error("the program that reads dumps ended before it was finished; the dump may be damaged")]
    ReaderEnded,
    /// The process that reads dumps told nothing for too long and was ended.
    #[error("the program that reads dumps did not go on for {seconds} seconds and was ended; the dump may be damaged")]
    ReaderSilent {
        /// How long it was waited for.
        seconds: u64,
    },
    /// What was read from the dump contradicts itself.
    #[error("what was read from the dump contradicts itself")]
    Contradiction,
    /// The file is no dump or is damaged.
    #[error("the file is no dump of a process, or it is damaged")]
    Unreadable,
    /// The program has no .NET runtime that could be asked.
    #[error("there is no .NET runtime in the dump, or the program was compiled ahead of time")]
    NoRuntime,
    /// The dump does not have the heap.
    #[error("the dump does not have the heap of the program; it needs one that was made with the heap")]
    NoHeap,
    /// The part of the runtime that explains its memory is not on this computer.
    #[error("the dump can only be read where the runtime of the program is installed, which is version {runtime_version}")]
    MissingRuntimePart {
        /// The version of the runtime.
        runtime_version: String,
    },
    /// The dump is from another kind of computer.
    #[error("the dump is from another kind of computer ({system}) and can only be read there")]
    OtherComputer {
        /// The operating system and the processor architecture.
        system: String,
    },
    /// There is more in the dump than a snapshot may have.
    #[error("the dump has more {what} than a snapshot can have")]
    TooLarge {
        /// What there is too much of.
        what: &'static str,
    },
    /// The drive has too little space.
    #[error("too little space is free on the drive of the temporary files for the dump and what is read from it")]
    TooLittleSpace,
    /// The files with what is in the dump cannot be written.
    #[error("what is in the dump cannot be written among the temporary files")]
    NotWritable,
}

/// Why a file with a snapshot cannot be read or written (MEMPROF-123, MEMPROF-124). The messages can be shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SnapshotFileError {
    /// The operating system did not let Rustide read the file.
    #[error("the file cannot be read: {reason}")]
    Unreadable {
        /// What the operating system reported.
        reason: String,
    },
    /// The operating system did not let Rustide write the file.
    #[error("the file cannot be written: {reason}")]
    Unwritable {
        /// What the operating system reported.
        reason: String,
    },
    /// Writing the file would leave too little room on its drive (MEMPROF-153).
    #[error("less than {} GB would stay free on the drive for kept snapshots", minimum / (1024 * 1024 * 1024))]
    DriveFull {
        /// How many bytes have to stay free.
        minimum: u64,
    },
    /// The file does not begin as those with a snapshot do.
    #[error("this is no file with a memory snapshot")]
    NoSnapshot,
    /// Another version of Rustide wrote the file in a format that this one does not know.
    #[error("the file has version {version} of the format for snapshots, which this Rustide does not know")]
    UnknownVersion {
        /// The version of the format.
        version: u32,
    },
    /// The file ends before what it should have.
    #[error("the file is cut off")]
    CutOff,
    /// A part of the file is not as Rustide writes it.
    #[error("the file is damaged: its part \"{part}\" makes no sense")]
    Damaged {
        /// What the part is about.
        part: &'static str,
    },
    /// The file does not have a part that every snapshot has.
    #[error("the file is damaged: it has no part \"{part}\"")]
    Missing {
        /// What the part is about.
        part: &'static str,
    },
    /// A name in the file is longer than Rustide writes any.
    #[error("the file has a name with more than {limit} characters")]
    NameTooLong {
        /// How many characters a name can have.
        limit: usize,
    },
    /// The snapshot is not finished, so that there is nothing to write yet.
    #[error("the snapshot can be saved as soon as its objects are linked")]
    NotReady,
}

/// Why a command of a memory session did nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemorySessionError {
    /// A snapshot is being worked on, in this or another session (MEMPROF-039).
    #[error("another snapshot is still being worked on, and only one is at a time")]
    Busy,
    /// The program is paused, so that its runtime tells nothing (MEMPROF-037).
    #[error("the program is paused; a snapshot can be taken while it runs")]
    ProgramPaused,
    /// The program has ended.
    #[error("the program has ended")]
    ProgramEnded,
    /// The session is no longer attached to the program.
    #[error("the session is no longer attached to the program")]
    Detached,
    /// The session is about a snapshot from a file, so there is no program to ask.
    #[error("the snapshot comes from a file, so there is no program to take another one of")]
    FromFile,
    /// The program is asked to do something already.
    #[error("the program is still collecting its garbage")]
    Collecting,
    /// The allocations are being recorded already (MEMPROF-097).
    #[error("the allocations of the program are being recorded already")]
    Recording,
    /// Nobody records the allocations.
    #[error("the allocations of the program are not being recorded")]
    NotRecording,
    /// There is no room for more allocations.
    #[error("the record of the allocations is full: {limit}")]
    RecordFull {
        /// The limit that was reached.
        limit: rustide_heap_snapshot::AllocationLimit,
    },
    /// The snapshot comes from a file, so its time is none of the session.
    #[error("the snapshot comes from a file, so nobody has recorded what was allocated before it")]
    NotOfSession,
    /// The present comparison is not a finished one of the two snapshots.
    #[error("the two snapshots have to be compared before it is known what was collected between them")]
    NotCompared,
    /// Nobody knows which objects came between the two snapshots (MEMPROF-043).
    #[error("it is not known what was collected: {error}")]
    Unfollowed {
        /// Why not.
        error: UnfollowedError,
    },
    /// The session has no such snapshot.
    #[error("there is no such snapshot")]
    UnknownSnapshot,
    /// The snapshot has no list of types yet.
    #[error("the snapshot is not ready to be opened")]
    NotOpen,
    /// A snapshot cannot be compared with itself.
    #[error("two different snapshots are needed for a comparison")]
    SameSnapshot,
    /// There is nothing to work out: the retained sizes are known, or are being worked out.
    #[error("the retained sizes of the snapshot are not missing")]
    NothingMissing,
    /// The operating system gave no thread to work on.
    #[error("no thread could be started: {reason}")]
    NoThread {
        /// What the operating system reported.
        reason: String,
    },
}

/// Why it is not known which objects of two snapshots are the same (MEMPROF-044). The messages can be shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UnfollowedError {
    /// Nobody has followed the objects, because the user does not want it.
    #[error("the objects were not followed between the two snapshots; the setting Follow Objects does that for later snapshots")]
    Off,
    /// One of the snapshots comes from a file, whose objects have nothing to do with those of the session (MEMPROF-045).
    #[error("one of the snapshots comes from a file, and only objects of the same session can be followed")]
    FromFile,
    /// The session is no longer attached to the program.
    #[error("the session is no longer attached to the program")]
    Detached,
    /// The runtime did not tell in time what the collection of a snapshot has done.
    #[error("the program did not tell in time which objects the collection for a snapshot has moved")]
    Untold,
    /// It is not known what survived a collection between them.
    #[error("{error}")]
    Survival {
        /// What went wrong.
        error: rustide_process_diagnostics::SurvivalError,
    },
    /// The survivors cannot be worked out.
    #[error("the surviving objects cannot be worked out: {error}")]
    Analysis {
        /// What went wrong.
        #[from]
        error: rustide_heap_snapshot::HeapSnapshotError,
    },
    /// The operating system gave no thread for it.
    #[error("no thread could be started: {reason}")]
    NoThread {
        /// What the operating system reported.
        reason: String,
    },
}

/// Why a question about the objects of a snapshot has no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemoryQueryError {
    /// What the answer needs is still being worked out, or could not be (MEMPROF-034, MEMPROF-125).
    #[error("the snapshot does not know that yet")]
    NotReady,
    /// The answer needs texts or values, which only a snapshot with contents has (MEMPROF-112).
    #[error("the snapshot has no texts and values; one that is taken with contents does")]
    WithoutContents,
    /// The question was canceled, or the snapshot contradicts itself.
    #[error("{error}")]
    Analysis {
        /// What went wrong.
        #[from]
        error: rustide_heap_snapshot::HeapSnapshotError,
    },
}

/// Why a command of a debugging session did nothing (DEBUGRUN-075).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DebugSessionError {
    /// The command needs a paused program.
    #[error("the program is not paused: the debugging session is {}", .state.name())]
    NotPaused {
        /// The state the session is in.
        state: DebugSessionState,
    },
    /// The command needs a running program.
    #[error("the program does not run: the debugging session is {}", .state.name())]
    NotRunning {
        /// The state the session is in.
        state: DebugSessionState,
    },
    /// The debugger was asked to let the program run on or take a step, and has not answered yet.
    #[error("the debugger was asked already to let the program run on")]
    AlreadyResuming,
    /// An expression of the user is being evaluated, and there is one at a time.
    #[error("the program is still working on the expression before")]
    AlreadyEvaluating,
    /// The debugger has not listed the calls of the current thread yet, so no other thread can be chosen (DEBUGRUN-168).
    #[error("the debugger is still listing the calls of the current thread")]
    StillListingCalls,
    /// The debugger has listed no such thread of the paused program.
    #[error("the paused program has no thread with the number {thread_id}")]
    NoSuchThread {
        /// The number of the thread.
        thread_id: DebuggedThreadId,
    },
    /// The debugger never told a thread of the program, and it lets a program run on only by one of its threads.
    #[error("the debugger has not told any thread of the program")]
    NoThreadKnown,
}

/// Why a condition or a message of a breakpoint makes no sense (BREAKPOINT-080, BREAKPOINT-084). The texts are the ones the user sees, and repeat nothing of
/// what the user wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BreakpointSettingsError {
    /// There is nothing in it.
    #[error("It is empty.")]
    Empty,
    /// It is longer than a breakpoint keeps.
    #[error("It has more than 4,096 characters.")]
    TooLong,
    /// It has a line end or another character that cannot be shown.
    #[error("It has a line end or another control character.")]
    ControlCharacter,
    /// A brace has no partner.
    #[error("A brace has no partner. Write a brace twice to have one in the message.")]
    UnbalancedBraces,
    /// There is no expression between two braces.
    #[error("There is no expression between two braces.")]
    EmptyBraces,
    /// The debugger does not tell what the name stands for.
    #[error("The debugger does not tell {name}.")]
    NameNotKnown {
        /// The name.
        name: &'static str,
    },
    /// A breakpoint cannot be hit for the zeroth time.
    #[error("The number of hits has to be 1 or more.")]
    NoHits,
    /// A breakpoint would wait until it was hit itself, also through others.
    #[error("A breakpoint cannot wait for itself, also not through others.")]
    WaitsForItself,
}

/// Why a host that was started cannot be talked to any more.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostMessageError {
    /// The host has ended, or closed its output.
    #[error("the host exited")]
    Exited,
    /// The host's output could not be read.
    #[error("cannot read from the host: {reason}")]
    Unreadable {
        /// The operating system's reason.
        reason: String,
    },
    /// The host's input could not be written.
    #[error("cannot write to the host: {reason}")]
    Unwritable {
        /// The operating system's reason.
        reason: String,
    },
    /// The first message was not the ready notification.
    #[error("the host did not start with its ready notification")]
    NotReady,
    /// The host speaks another version of the protocol.
    #[error("the host speaks protocol version {version} instead of {PROTOCOL_VERSION}")]
    OtherVersion {
        /// The version the host speaks.
        version: u32,
    },
    /// What was read or written is no message.
    #[error(transparent)]
    Invalid(#[from] ProtocolError),
}

/// Why reading or saving a document failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextFileError {
    /// The file could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file is not text in an encoding the editor reads.
    #[error("cannot open {path:?} as text: {source}")]
    NotText {
        /// The file.
        path: PathBuf,
        /// Why its bytes are not text.
        source: TextError,
    },
    /// The file has more bytes than are read.
    #[error("cannot read {path:?}: it has more than {most_bytes} bytes")]
    TooLarge {
        /// The file.
        path: PathBuf,
        /// The most bytes that it may have.
        most_bytes: u64,
    },
    /// The file could not be written.
    #[error("cannot save {path:?}: {reason}")]
    Unwritable {
        /// The file.
        path: PathBuf,
        /// The operating system's reason, or the character that the file's encoding does not have.
        reason: String,
    },
    /// The file holds another text than the one that was to be changed.
    #[error("cannot change {path:?}: its text was changed meanwhile")]
    Changed {
        /// The file.
        path: PathBuf,
    },
}

impl TextFileError {
    /// Returns why, without the file, for a list that names the file itself.
    pub fn reason(&self) -> String {
        match self {
            Self::Unreadable { reason, .. } | Self::Unwritable { reason, .. } => reason.clone(),
            Self::NotText { source, .. } => source.to_string(),
            Self::TooLarge { most_bytes, .. } => format!("it has more than {most_bytes} bytes"),
            Self::Changed { .. } => "its text was changed meanwhile".to_owned(),
        }
    }
}

/// Why an answer of the language host that changes files cannot be used, which holds for the answer as a whole (RENAME-033).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileEditsError {
    /// It changes more files than an answer may.
    #[error("the answer changes {count} files, which is more than it may")]
    TooManyFiles {
        /// How many files it changes.
        count: usize,
    },
    /// It has more edits than an answer may.
    #[error("the answer has {count} edits, which is more than it may")]
    TooManyEdits {
        /// How many edits it has.
        count: usize,
    },
    /// A path does not say by itself where its file is.
    #[error("{path:?} is not the absolute path of a file")]
    NotAbsolute {
        /// The path.
        path: PathBuf,
    },
    /// Two entries are about the same file.
    #[error("{path:?} comes twice")]
    Twice {
        /// The path, as the second entry has it.
        path: PathBuf,
    },
    /// An entry has both a version and a hash, neither, or a hash that is none.
    #[error("it is not clear which text of {path:?} is changed")]
    UnclearText {
        /// The file.
        path: PathBuf,
    },
    /// A place is outside the text, inside a character, out of order or overlapping another.
    #[error("an edit does not fit into {path:?}: {reason}")]
    WrongPlace {
        /// The file.
        path: PathBuf,
        /// What is wrong with the place.
        reason: String,
    },
}

/// Why reading or writing a file in the folder of the user's configuration failed, whichever file it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ConfigurationFileError {
    /// The file exists and could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file makes no sense, and was kept under another name.
    #[error("{path:?} makes no sense and was kept as {kept_as:?}: {reason}")]
    Broken {
        /// The file, which no longer exists.
        path: PathBuf,
        /// What the file is called now.
        kept_as: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The file, or what is needed to write it, could not be written.
    #[error("cannot write {path:?}: {reason}")]
    Unwritable {
        /// The file or folder that could not be written.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

/// Why reading or writing the settings file failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsFileError {
    /// The file exists and could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The settings file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file is not a JSON object, and was kept under another name.
    #[error("{path:?} does not hold settings and was kept as {kept_as:?}: {reason}")]
    Broken {
        /// The settings file, which no longer exists.
        path: PathBuf,
        /// What the file is called now.
        kept_as: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The file, or what is needed to write it, could not be written.
    #[error("cannot write {path:?}: {reason}")]
    Unwritable {
        /// The file or folder that could not be written.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

impl From<ConfigurationFileError> for SettingsFileError {
    fn from(error: ConfigurationFileError) -> Self {
        match error {
            ConfigurationFileError::Unreadable { path, reason } => Self::Unreadable { path, reason },
            ConfigurationFileError::Broken { path, kept_as, reason } => Self::Broken { path, kept_as, reason },
            ConfigurationFileError::Unwritable { path, reason } => Self::Unwritable { path, reason },
        }
    }
}

/// Why reading or writing the file of the window layout failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WindowLayoutFileError {
    /// The file exists and could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The file of the window layout.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file is no window layout, and was kept under another name.
    #[error("{path:?} does not hold a window layout and was kept as {kept_as:?}: {reason}")]
    Broken {
        /// The file of the window layout, which no longer exists.
        path: PathBuf,
        /// What the file is called now.
        kept_as: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// A newer Rustide wrote the file, in a way that this one would misread. It stays as it is (DOCK-052).
    #[error("{path:?} has the format {format} of a newer Rustide")]
    Newer {
        /// The file of the window layout.
        path: PathBuf,
        /// The number of its format.
        format: u64,
    },
    /// The file, or what is needed to write it, could not be written.
    #[error("cannot write {path:?}: {reason}")]
    Unwritable {
        /// The file or folder that could not be written.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

/// Why a copy of a document's unsaved changes could not be written, read or removed. No message names the document, because messages go into the log
/// (RECOVER-011).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecoveryError {
    /// The text is longer than one copy may be.
    #[error("the text is longer than {limit} bytes")]
    TooLarge {
        /// The longest text in bytes.
        limit: usize,
    },
    /// All texts together would be longer than they may be.
    #[error("all unsaved texts together are longer than {limit} bytes")]
    AllTooLarge {
        /// The longest length of all texts together in bytes.
        limit: usize,
    },
    /// There are as many copies as there may be.
    #[error("more than {limit} documents have unsaved changes")]
    TooMany {
        /// The highest number of copies.
        limit: usize,
    },
    /// The disk refused to write, rename or delete the copy, or to make the folder for it.
    #[error("the copy cannot be written: {reason}")]
    Unwritable {
        /// The operating system's reason.
        reason: String,
    },
    /// The copy or the folder for copies could not be read.
    #[error("the copy cannot be read: {reason}")]
    Unreadable {
        /// The operating system's reason.
        reason: String,
    },
    /// The copy is not as it was written, so nothing of it is given out.
    #[error("the copy is damaged: {reason}")]
    Damaged {
        /// What is wrong with it.
        reason: String,
    },
    /// A newer Rustide wrote the copy, in a way that this one cannot read.
    #[error("the copy is of a newer Rustide")]
    Newer,
    /// The copy was removed before.
    #[error("the copy is not there any more")]
    Gone,
}
/// Why the list of the solutions that were open last could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecentSolutionsFileError {
    /// The file could not be read or written, or makes no sense and was kept under another name.
    #[error("the list of recent solutions cannot be used: {reason}")]
    Unusable {
        /// What is wrong, with the path of the file.
        reason: String,
    },
    /// A newer Rustide wrote the file, in a way that this one would misread. It stays as it is.
    #[error("{path:?} has the format {format} of a newer Rustide")]
    Newer {
        /// The file.
        path: PathBuf,
        /// The number of its format.
        format: u64,
    },
}

/// Why what was chosen for the projects that were created last could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectChoicesFileError {
    /// The file could not be read or written, or makes no sense and was kept under another name.
    #[error("the choices for new projects cannot be used: {reason}")]
    Unusable {
        /// What is wrong, with the path of the file.
        reason: String,
    },
    /// A newer Rustide wrote the file, in a way that this one would misread. It stays as it is.
    #[error("{path:?} has the format {format} of a newer Rustide")]
    Newer {
        /// The file.
        path: PathBuf,
        /// The number of its format.
        format: u64,
    },
}

/// Why reading or writing the file of the configurations chosen last for each solution failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RememberedConfigurationsFileError {
    /// The file could not be read or written, or makes no sense and was kept under another name.
    #[error("the remembered configurations cannot be used: {reason}")]
    Unusable {
        /// What is wrong, with the path of the file.
        reason: String,
    },
    /// A newer Rustide wrote the file, in a way that this one would misread. It stays as it is.
    #[error("{path:?} has the format {format} of a newer Rustide")]
    Newer {
        /// The file.
        path: PathBuf,
        /// The number of its format.
        format: u64,
    },
}

/// Why reading or writing the file of the breakpoints failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BreakpointsFileError {
    /// The file could not be read or written, or makes no sense and was kept under another name.
    #[error("the kept breakpoints cannot be used: {reason}")]
    Unusable {
        /// What is wrong, with the path of the file.
        reason: String,
    },
    /// A newer Rustide wrote the file, in a way that this one would misread. It stays as it is.
    #[error("{path:?} has the format {format} of a newer Rustide")]
    Newer {
        /// The file.
        path: PathBuf,
        /// The number of its format.
        format: u64,
    },
}

/// Why the launch profiles of a solution could not be read or changed (REFS-061 to REFS-063). The messages name files by their names alone.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LaunchProfilesError {
    /// A file could not be read.
    #[error("{file} cannot be read: {reason}")]
    Unreadable {
        /// The name of the file.
        file: String,
        /// What the operating system reported, or what is there instead.
        reason: String,
    },
    /// A file is larger than any that Rustide reads.
    #[error("{file} is too large")]
    TooLarge {
        /// The name of the file.
        file: String,
    },
    /// A file is something else than a list of profiles.
    #[error("{file} is not a list of launch profiles: {reason}")]
    NotProfiles {
        /// The name of the file.
        file: String,
        /// What is wrong with its text.
        reason: String,
    },
    /// A file could not be written, or may not be.
    #[error("{file} was not written: {}", source.reason())]
    Unwritable {
        /// The name of the file.
        file: String,
        /// Why.
        source: TextFileError,
    },
    /// Other programs wrote a file again and again.
    #[error("{file} was changed again and again meanwhile")]
    KeepsChanging {
        /// The name of the file.
        file: String,
    },
    /// The name cannot be that of a profile.
    #[error("a name has 1 to 200 characters, without control characters and without spaces around it")]
    BadName,
    /// Another profile has the name, or one that differs from it only in letter case.
    #[error("there is a launch profile \"{name}\" already")]
    NameTaken {
        /// The name.
        name: String,
    },
    /// There is no such profile.
    #[error("there is no launch profile \"{name}\"")]
    NoProfile {
        /// The name.
        name: String,
    },
    /// The profile does not start the project.
    #[error("the launch profile has no action for the project")]
    NoProject,
    /// The profile starts fewer projects.
    #[error("the launch profile starts {count} projects, so the position is not there")]
    NoPosition {
        /// How many projects it starts.
        count: usize,
    },
    /// The path of the project cannot be written.
    #[error("the path of the project cannot be written as text")]
    PathNotText,
    /// Another program has written something as the projects of the profile that is no list.
    #[error("the projects of the launch profile are written in a way that Rustide does not know")]
    NotUnderstood,
    /// The profile was changed while it was moved to the other file.
    #[error("the launch profile was changed meanwhile")]
    ChangedMeanwhile,
    /// The profile was added to the other file, but is still in the first one too.
    #[error("the launch profile is in both files now, because it could not be taken out of the first: {reason}")]
    LeftInBoth {
        /// Why it could not be taken out.
        reason: String,
    },
    /// One of two files was written and could not be put back when the other one could not be written.
    #[error("only a part of the changes was made, and {file} could not be put back: {reason}")]
    HalfWritten {
        /// The name of the file that holds its part of the changes.
        file: String,
        /// Why the other one was not written.
        reason: String,
    },
}

/// Why breakpoints could not be exported or imported. No message repeats what is in the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SharedBreakpointsFileError {
    /// There is a file already, which may not be replaced.
    #[error("there is a file with that name already")]
    Exists,
    /// No breakpoint can be written.
    #[error("none of the breakpoints is in the folder of the solution")]
    Nothing,
    /// The file could not be written.
    #[error("the file cannot be written: {reason}")]
    Unwritable {
        /// What the operating system reported.
        reason: String,
    },
    /// The file could not be read.
    #[error("the file cannot be read: {reason}")]
    Unreadable {
        /// What the operating system reported.
        reason: String,
    },
    /// The file is larger than any that Rustide writes.
    #[error("the file is too large")]
    TooLarge,
    /// The file is something else.
    #[error("the file does not hold breakpoints that Rustide exported")]
    NotBreakpoints,
    /// An entry of the file runs code of the program, and whoever reads it may not have it do so.
    #[error("a breakpoint in the file has an expression or a message")]
    RunsCode,
    /// Another Rustide wrote the file, in a way that this one would misread.
    #[error("the file has a format that this Rustide does not know")]
    UnknownFormat,
}

impl From<ConfigurationFileError> for BreakpointsFileError {
    fn from(error: ConfigurationFileError) -> Self {
        Self::Unusable { reason: error.to_string() }
    }
}

impl From<ConfigurationFileError> for RememberedConfigurationsFileError {
    fn from(error: ConfigurationFileError) -> Self {
        Self::Unusable { reason: error.to_string() }
    }
}

impl From<ConfigurationFileError> for ProjectChoicesFileError {
    fn from(error: ConfigurationFileError) -> Self {
        Self::Unusable { reason: error.to_string() }
    }
}

impl From<ConfigurationFileError> for RecentSolutionsFileError {
    fn from(error: ConfigurationFileError) -> Self {
        Self::Unusable { reason: error.to_string() }
    }
}

impl From<ConfigurationFileError> for WindowLayoutFileError {
    fn from(error: ConfigurationFileError) -> Self {
        match error {
            ConfigurationFileError::Unreadable { path, reason } => Self::Unreadable { path, reason },
            ConfigurationFileError::Broken { path, kept_as, reason } => Self::Broken { path, kept_as, reason },
            ConfigurationFileError::Unwritable { path, reason } => Self::Unwritable { path, reason },
        }
    }
}

/// Why an AI agent may not write something: nobody would know of it later (MCPOPTIONS-067, GITBASE-103). The texts are the ones the agent is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AgentNoteError {
    /// It would change files that the projects are built from.
    #[error("This did not run. Rustide could not note that an AI agent changes files that the projects are built from.")]
    Projects,
    /// It would change files of a Git repository for which a program is configured that Git runs for reading (GITBASE-103).
    #[error("This did not run. Rustide could not note that an AI agent changes files of this Git repository.")]
    Repository,
}

/// Why something could not be remembered about a solution.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolutionStateError {
    /// The name could lead out of the solution's folder in `.rt`, or to something else than a file.
    #[error("{name:?} cannot be the name of something that is remembered about a solution")]
    InvalidName {
        /// The refused name.
        name: String,
    },
    /// A file, a folder or the key cannot be written.
    #[error("cannot write {path:?}: {reason}")]
    Unwritable {
        /// What could not be written.
        path: PathBuf,
        /// Why, as the operating system reported it.
        reason: String,
    },
}

/// Why a name cannot be used for a new file or folder (FILEOP-023, FILEOP-075). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NewItemNameError {
    /// There is no name, or none but `.`.
    #[error("Enter a name.")]
    Empty,
    /// The name leads out of the folder the item is made in.
    #[error("Only names and folders below this one are possible here.")]
    OutsideFolder,
    /// A list has nothing at one side of a comma.
    #[error("A name is missing between two commas.")]
    MissingBetweenCommas,
    /// A list has the same name twice, or one that would be both a file and a folder.
    #[error("{name} is in the list twice.")]
    Twice {
        /// The name, as it was written the second time.
        name: String,
    },
    /// The name has a character that Windows does not allow.
    #[error("A name cannot contain {}.", visible(*character))]
    ForbiddenCharacter {
        /// The character.
        character: char,
    },
    /// The name ends with a dot, which Windows would drop.
    #[error("A name cannot end with a dot.")]
    TrailingDot,
    /// Windows keeps the name for a device, such as `CON`.
    #[error("Windows reserves this name.")]
    Reserved,
    /// The name has more characters than file systems allow.
    #[error("The name is too long.")]
    TooLong,
}

/// Returns `character` as it can be shown in a sentence: a control character by its number.
fn visible(character: char) -> String {
    if character.is_control() { format!("the character U+{:04X}", u32::from(character)) } else { character.to_string() }
}

/// Why a file or folder could not be made. The texts are the ones the user sees (FILEOP-024, FILEOP-180).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileOperationError {
    /// A file or folder has the name already. It was not touched.
    #[error("{} already exists here.", name_of(path))]
    AlreadyExists {
        /// What has the name.
        path: PathBuf,
    },
    /// The operating system could not do it.
    #[error("{} could not be created: {reason}.", name_of(path))]
    Failed {
        /// The file or folder that could not be made.
        path: PathBuf,
        /// Why, in our words.
        reason: FailureReason,
        /// What the operating system reported, for the log.
        system_message: String,
    },
}

impl FileOperationError {
    /// Returns the name of the file or folder that could not be made.
    pub fn item_name(&self) -> String {
        let (Self::AlreadyExists { path } | Self::Failed { path, .. }) = self;
        name_of(path)
    }

    /// Returns why it could not be made, in our words, as a part of the sentence that the error itself is.
    pub fn reason(&self) -> String {
        match self {
            Self::AlreadyExists { .. } => "already exists here".to_owned(),
            Self::Failed { reason, .. } => reason.to_string(),
        }
    }

    /// Returns the error of making the file or folder at `path`, for which the operating system reported `error`.
    pub(crate) fn of_creating(path: &Path, error: &io::Error) -> Self {
        let path = path.to_path_buf();
        if error.kind() == ErrorKind::AlreadyExists {
            Self::AlreadyExists { path }
        } else {
            Self::Failed { path, reason: FailureReason::of(error), system_message: error.to_string() }
        }
    }
}

/// Why a file with a limit of its size was not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LimitedReadError {
    /// It is larger than the limit.
    #[error("it is too large")]
    TooLarge,
    /// It could not be read.
    #[error("{reason}")]
    Unreadable {
        /// What the operating system reported, or what is there instead.
        reason: String,
    },
}

/// Why the launch settings of a project cannot be used (DEBUGRUN-184). The texts are parts of the sentence that the user sees. None of them has a value of the
/// file in it, since that can be secret.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LaunchSettingsError {
    /// The file could not be read.
    #[error("its Properties/launchSettings.json cannot be read: {reason}")]
    Unreadable {
        /// What the operating system reported, or what is there instead.
        reason: String,
    },
    /// The file is larger than any that Rustide reads.
    #[error("its Properties/launchSettings.json is too large")]
    TooLarge,
    /// The file is not valid JSON.
    #[error("its Properties/launchSettings.json is not valid at line {line}, column {column}")]
    Broken {
        /// The line of the mistake, counted from one.
        line: usize,
        /// Its column, counted from one.
        column: usize,
    },
    /// A setting has another kind of value than it should.
    #[error("its Properties/launchSettings.json has a value of the wrong kind ({setting})")]
    WrongKind {
        /// The setting.
        setting: String,
    },
    /// A setting names a property of MSBuild that Rustide does not know.
    #[error("its Properties/launchSettings.json names a property of MSBuild that Rustide does not know there ({setting})")]
    UnknownProperty {
        /// The setting.
        setting: String,
    },
    /// The working folder does not exist.
    #[error("the workingDirectory in its Properties/launchSettings.json is not there")]
    NoWorkingFolder,
}

impl From<LimitedReadError> for LaunchSettingsError {
    fn from(error: LimitedReadError) -> Self {
        match error {
            LimitedReadError::TooLarge => Self::TooLarge,
            LimitedReadError::Unreadable { reason } => Self::Unreadable { reason },
        }
    }
}

/// Why the properties in a project file could not be read or changed (PROJPROP-036). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectPropertiesError {
    /// The text is not that of a project file.
    #[error("{} cannot be read as a project file: {reason}.", name_of(path))]
    NotAProject {
        /// The project file.
        path: PathBuf,
        /// What is wrong with its text.
        reason: String,
    },
    /// The file does something else at a build event than running commands.
    #[error("{} does more at this event than running commands, so it has to be changed there by hand.", name_of(path))]
    OtherEvent {
        /// The project file.
        path: PathBuf,
    },
}

/// Why the references in a project file could not be read or changed (REFS-012, REFS-021). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectReferencesError {
    /// The text is not that of a project file.
    #[error("{} cannot be read as a project file: {reason}.", name_of(path))]
    NotAProject {
        /// The project file.
        path: PathBuf,
        /// What is wrong with its text.
        reason: String,
    },
    /// The file does not name the project.
    #[error("{project} is not named in {} itself, but in a file that it imports or through another project. Change it there first.", name_of(path))]
    NamedElsewhere {
        /// The project file.
        path: PathBuf,
        /// The name of the project that it does not name.
        project: String,
    },
    /// The file may name the project in a way that only MSBuild can tell.
    #[error("{} names projects by properties or patterns, so {project} has to be taken out there by hand.", name_of(path))]
    Unclear {
        /// The project file.
        path: PathBuf,
        /// The name of the project that was to be taken out.
        project: String,
    },
    /// The path of a project has characters that a project file cannot hold.
    #[error("The path of {project} cannot be written in a project file.")]
    PathNotText {
        /// The name of that project.
        project: String,
    },
}

/// The error returned when the NuGet configuration files cannot be read or changed as wanted. The messages stand on the page of the options window and go to
/// agents, so they name a file without its folder, and never quote it, because it can hold a password (OPTNUGET-020).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NugetFilesError {
    /// A file cannot be read.
    #[error("{file} cannot be read: {reason}")]
    Unreadable {
        /// The name of the file.
        file: String,
        /// Why not.
        reason: String,
    },
    /// A file is not valid.
    #[error("{file} is no valid NuGet configuration file, so nothing is written to it. Open it and correct it.")]
    Broken {
        /// The name of the file.
        file: String,
    },
    /// No file can be written.
    #[error("There is no NuGet configuration file that can be written.")]
    NoFile,
    /// The change needs a file for the whole computer.
    #[error("{file} decides that for the whole computer, and Rustide does not write that file.")]
    OnlyReadable {
        /// The name of the file.
        file: String,
    },
    /// The source is one for the whole computer.
    #[error("This source is set for the whole computer. It can only be switched on and off.")]
    MachineWide,
    /// No source has the name.
    #[error("There is no source with this name.")]
    UnknownSource,
    /// A source has the name already.
    #[error("Another source has this name already.")]
    KnownName,
    /// The name cannot be one of a source.
    #[error("A source needs a name of at most 256 characters in one line.")]
    NoName,
    /// The address cannot be one of a source.
    #[error("A source needs the address of a web server, or the full path of a folder.")]
    NoAddress,
    /// Another server would get an account.
    #[error("{file} holds an account for a source with this name, which another server would get then. Take the account out of the file first.")]
    AccountKept {
        /// The name of the file.
        file: String,
    },
    /// The source is the first or the last one.
    #[error("The source cannot move further.")]
    NoPlace,
    /// The neighbor of the source is in another file.
    #[error("The next source is in another configuration file, and the order of the files decides which one comes first.")]
    OtherFile,
    /// The pattern is none that NuGet takes.
    #[error("A pattern is the name of a package, or the beginning of one with a star at its end.")]
    NoPattern,
    /// No source was chosen for a pattern.
    #[error("Choose at least one source for the pattern.")]
    NoSourceChosen,
    /// The mapping does not have the pattern.
    #[error("The mapping does not have this pattern.")]
    UnknownPattern,
}

/// Why the entries of a project file cannot follow a file or folder that gets another name or goes (FILEOP-097). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EntryChangeError {
    /// The text is not that of a project file.
    #[error("{} cannot be read as a project file: {reason}.", name_of(path))]
    NotAProject {
        /// The project file.
        path: PathBuf,
        /// What is wrong with its text.
        reason: String,
    },
    /// The file may name the file or folder in a way that only MSBuild can tell.
    #[error("{} names {item} by a property, so it has to be changed there by hand first.", name_of(path))]
    Unclear {
        /// The project file.
        path: PathBuf,
        /// The name of the file or folder.
        item: String,
    },
}

/// Why a file or folder cannot get another name or go (FILEOP-082, FILEOP-092, FILEOP-097). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ItemPlanError {
    /// The solution file names it or something below it, or a project imports that, and would have to follow.
    #[error("This would change {}, which Rustide cannot do yet.", name_of(path))]
    WouldChange {
        /// That file: the solution file or a project file.
        path: PathBuf,
    },
    /// An entry in a file that a project imports names it, which other projects may use too.
    #[error("{item} is named in {}. Change it there first.", name_of(path))]
    NamedInImport {
        /// The name of the file or folder.
        item: String,
        /// The imported file.
        path: PathBuf,
    },
    /// The project leaves out the folder that something is to come into (FILEOP-010).
    #[error("{} leaves this folder out.", path.file_stem().unwrap_or_default().to_string_lossy())]
    FolderLeftOut {
        /// The project file.
        path: PathBuf,
    },
    /// The entries of a project file cannot follow.
    #[error(transparent)]
    Entry(#[from] EntryChangeError),
}

impl ItemPlanError {
    /// Returns the file that the message names beside the item, which an agent may read only when it may use the file.
    pub fn path(&self) -> &Path {
        match self {
            Self::WouldChange { path }
            | Self::NamedInImport { path, .. }
            | Self::FolderLeftOut { path }
            | Self::Entry(EntryChangeError::NotAProject { path, .. } | EntryChangeError::Unclear { path, .. }) => path,
        }
    }
}

/// Why the references to packages in a project file, or the versions in a central file, could not be changed (NUGET-057). The texts are the ones the user sees.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PackageReferencesError {
    /// The text is not that of a project file.
    #[error("{} cannot be read as a project file: {reason}.", name_of(path))]
    NotAProject {
        /// The project file.
        path: PathBuf,
        /// What is wrong with its text.
        reason: String,
    },
    /// The file does not name the package.
    #[error("{package} is not named in {} itself, but in a file that it imports. Change it there.", name_of(path))]
    NotNamed {
        /// The project file.
        path: PathBuf,
        /// The name of the package.
        package: String,
    },
    /// The file names the package already, perhaps under a condition.
    #[error("{} already has an entry for {package}. Change it there by hand.", name_of(path))]
    AlreadyNamed {
        /// The project file.
        path: PathBuf,
        /// The name of the package.
        package: String,
    },
    /// The reference counts only under a condition.
    #[error("{} names {package} under a condition, so it has to be changed there by hand.", name_of(path))]
    Conditional {
        /// The project file.
        path: PathBuf,
        /// The name of the package.
        package: String,
    },
    /// There are several entries for the package, or its version is not written where it is changed.
    #[error("{} names {package} in several entries or without a version of its own, so it has to be changed there by hand.", name_of(path))]
    NotSimple {
        /// The project file.
        path: PathBuf,
        /// The name of the package.
        package: String,
    },
    /// The name or the version has characters that neither of them can have.
    #[error("The name or the version of the package cannot be written into {}.", name_of(path))]
    Unwritable {
        /// The project file.
        path: PathBuf,
    },
}

/// Returns the name of the file or folder at `path`.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy()).into_owned()
}
