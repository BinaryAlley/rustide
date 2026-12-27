//! The comparison of two files of the user (COMPARE-066), from the command `comparison.compare-files`.

use std::{
    fs::{self, File},
    io::{self, BufRead as _, BufReader, ErrorKind},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_platform::{PathDestination, is_same_path};
use rustide_text::EncodingDetection;
use rustide_user_interface::{CommandDispatcher, FileAccess, ReturningTab, StatusMessage, SystemEncoding, TextByReader, register_returning_tabs};
use rustide_workspace::{TabWords, TextFile, TextFileError};

use crate::{
    AGENT_OPERATION_NOTE, AgentOperations, ComparisonWithFile, EarlierText, MAXIMUM_COMPARED_BYTES, SameVersionCheck, VersionReading, VersionWithoutText,
    comparison_document::{RightText, file_name, title_of},
};

/// Compares two files. Other features run it too, such as the Solution Explorer for the file that the user chooses.
const COMPARE_FILES: CommandId = CommandId::new("comparison.compare-files");

/// The kind of the words of a tab that compares two files (COMPARE-016).
const COMPARED_FILES: &str = "compared-files";

/// What the words call the file at the left.
const LEFT: &str = "left";

/// What the words call the file at the right.
const RIGHT: &str = "right";

/// How many bytes of a file are read at once to compare it as a whole.
const READ_SIZE: usize = 64 * 1024;

/// The input of [`COMPARE_FILES`].
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "leftPath",
        description: "The full path of the file at the left, which cannot be edited there.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "rightPath",
        description: "The full path of the file at the right, which can be edited.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// What is said when a file would be compared with itself.
const SAME_FILE: &str = "Both are the same file, so there is nothing to compare.";

/// What an agent reads in the place of a message that names a file which it may not use.
const NOT_COMPARED: &str = "A file cannot be compared.";

/// Shows the files that `arguments` name beside each other, once the left one is read. What goes wrong then is said in the status bar. An agent can use this
/// for files of its folders: their names decide here, and where they lead is looked up before anything is read (COMPARE-104). So it gets the number of an
/// operation, under which it reads how that ended (COMPARE-105).
///
/// # Errors
///
/// Returns why they cannot be compared: a path is missing or not a full one, an agent may not use a file, or both are the same.
fn compare_files(arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let (left, right) = (path_argument(arguments, "leftPath")?, path_argument(arguments, "rightPath")?);
    let (origin, access, detection) = (CommandDispatcher::origin(app), FileAccess::now(app), SystemEncoding::detection(app));
    // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
    access.check(&left, None)?;
    access.check(&right, None)?;
    if is_same_path(&left, &right) {
        return Err(SAME_FILE.to_owned());
    }
    let operation = (!access.is_unrestricted()).then(|| AgentOperations::start(app));
    let reading = app.background_executor().spawn(async move {
        // What refuses an agent names no file.
        access.check_on_disk(&left).and_then(|()| access.check_on_disk(&right)).map_err(TextByReader::new)?;
        let why_not = match fs::metadata(&left) {
            Ok(metadata) if !metadata.is_file() => "it is no file",
            Err(error) if error.kind() == ErrorKind::NotFound => "it is not there",
            Ok(_) | Err(_) => {
                // Two paths can lead to one file through a link. Both are open to an agent by now, so this tells it nothing new.
                let [of_left, of_right] = [&left, &right].map(|path| PathDestination::of(path));
                if of_left.path().zip(of_right.path()).is_some_and(|(left_file, right_file)| is_same_path(left_file, right_file)) {
                    return Err(TextByReader::new(SAME_FILE.to_owned()));
                }
                return Ok(read_comparison(left, right, detection));
            }
        };
        let message = format!("{} cannot be compared, because {why_not}.", file_name(&left));
        // The name of a file that is closed to agents is not told to them with the reason, nor that of one that leads to such a place.
        let destination = PathDestination::of(&left);
        Err(TextByReader::new(message).or_without(vec![left], NOT_COMPARED).or_without_place(destination, NOT_COMPARED))
    });
    app.spawn(async move |task_context| {
        let read = reading.await;
        task_context.update(|updated| {
            let opened = read
                .and_then(|comparison| CommandDispatcher::run_for(updated, origin, |origin_app| open_read(comparison, origin_app)).map_err(TextByReader::new));
            if let Err(message) = &opened {
                StatusMessage::set_by_reader(updated, message.clone());
            }
            if let Some(number) = operation {
                let access_now = FileAccess::of(updated, origin);
                AgentOperations::end(updated, number, opened.map_err(|message| message.for_reader(&access_now).to_owned()));
            }
        });
    })
    .detach();
    Ok(operation)
}

/// Reads the file at `left` for its comparison with that at `right`. Blocks, as [`read_file`] does.
fn read_comparison(left: PathBuf, right: PathBuf, detection: EncodingDetection) -> ComparisonWithFile {
    let earlier_text = read_file(&left, detection);
    ComparisonWithFile { file: right, earlier_path: left, earlier_version: "".into(), earlier_text, version: "".into() }
}

/// Shows `comparison` of two files in its tab, which comes back with its solution (COMPARE-016).
///
/// # Errors
///
/// Returns why it was not opened.
fn open_read(comparison: ComparisonWithFile, app: &mut App) -> Result<(), String> {
    let words = TabWords::new(COMPARED_FILES).with_path(LEFT, comparison.earlier_path.clone()).with_path(RIGHT, comparison.file.clone());
    comparison.open_with_other_file(words, app)
}

/// Returns the tab that `words` tell of, which compares two files. When one is gone by then, the tab says so (COMPARE-016, COMPARE-063).
fn returning_comparison(words: &TabWords, app: &mut App) -> Option<ReturningTab> {
    let (left, right) = (words.path(LEFT)?.to_path_buf(), words.path(RIGHT)?.to_path_buf());
    if is_same_path(&left, &right) {
        return None;
    }
    Some(ReturningTab {
        identifier: ComparisonWithFile::identifier_with_other_file(&left, &right, app),
        title: format!("Compare - {}", file_name(&right)).into(),
        guarded_title: Some(title_of(RightText::BesideOtherFile, &left, &right)),
        tooltip: format!("{}\n{}", left.display(), right.display()).into(),
        icon_name: "compare",
        open: Rc::new(move |open_app| {
            let (left, right, detection) = (left.clone(), right.clone(), SystemEncoding::detection(open_app));
            let reading = open_app.background_executor().spawn(async move { read_comparison(left, right, detection) });
            open_app.spawn(async move |task_context| {
                let comparison = reading.await;
                task_context.update(|shown_app| open_read(comparison, shown_app))
            })
        }),
    })
}

/// Returns what the file at `path` is, with its text in the encoding that `detection` finds. Blocks, so it is called on a background thread (AGENTS.md rule
/// 24).
fn read_file(path: &Path, detection: EncodingDetection) -> EarlierText {
    let metadata = fs::metadata(path).ok();
    let size = metadata.as_ref().map(fs::Metadata::len);
    let without_text = |reason: String| {
        let compared = path.to_path_buf();
        let check = SameVersionCheck::new(move |file| {
            have_same_bytes(&compared, file).inspect_err(|error| tracing::debug!(%error, "two files cannot be compared")).ok()
        });
        EarlierText::NotShown(VersionWithoutText { reason: reason.into(), size, date: metadata.and_then(|found| found.modified().ok()), check })
    };
    if size.is_some_and(|size| usize::try_from(size).map_or(true, |size| size > MAXIMUM_COMPARED_BYTES)) {
        return without_text(VersionWithoutText::TOO_LARGE.to_owned());
    }
    match TextFile::read_as(path, detection) {
        Ok(file) => file.into(),
        Err(error @ TextFileError::NotText { .. }) => without_text(VersionWithoutText::reason_of_no_text(&error.reason())),
        Err(error) => {
            let again = path.to_path_buf();
            EarlierText::Unreadable {
                reason: format!("{} cannot be read: {}", file_name(path), error.reason()).into(),
                reading: VersionReading::new(move || read_file(&again, detection)),
            }
        }
    }
}

/// Returns whether the files at `left` and `right` hold the same bytes. Of files with the same length it reads as much as is the same.
///
/// # Errors
///
/// Returns why one of them cannot be read.
fn have_same_bytes(left: &Path, right: &Path) -> io::Result<bool> {
    let (left, right) = (File::open(left)?, File::open(right)?);
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let (mut left, mut right) = (BufReader::with_capacity(READ_SIZE, left), BufReader::with_capacity(READ_SIZE, right));
    loop {
        let (of_left, of_right) = (left.fill_buf()?, right.fill_buf()?);
        let length = of_left.len().min(of_right.len());
        if length == 0 {
            return Ok(of_left.len() == of_right.len());
        }
        if of_left.get(..length) != of_right.get(..length) {
            return Ok(false);
        }
        left.consume(length);
        right.consume(length);
    }
}

/// Returns the full path that `arguments` have under `name`.
///
/// # Errors
///
/// Returns that there is none.
fn path_argument(arguments: &CommandArguments, name: &str) -> Result<PathBuf, String> {
    let path = arguments.get(name).map(Path::new).filter(|path| path.is_absolute());
    path.map(Path::to_path_buf).ok_or_else(|| format!("The argument {name} is the full path of a file."))
}

/// Registers the command, and how its tabs come back.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_comparing_files(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(COMPARE_FILES, "Compare Two Files")
        .with_icon("compare")
        .with_parameters(PARAMETERS)
        .with_agent_access(AgentAccess::Harmless)
        .with_result_note(AGENT_OPERATION_NOTE);
    register_returning_tabs(app, COMPARED_FILES, Rc::new(returning_comparison));
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(compare_files))
}
