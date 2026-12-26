//! The comparison of two files of the user (COMPARE-066), from the command `comparison.compare-files`.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_platform::{PathDestination, is_same_path};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage, SystemEncoding, TextByReader};
use rustide_workspace::TextFile;

use crate::{ComparisonWithFile, comparison_document::file_name};

/// Compares two files. Other features run it too, such as the Solution Explorer for the file that the user chooses.
const COMPARE_FILES: CommandId = CommandId::new("comparison.compare-files");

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

/// What an agent reads in the place of a message that names a file which it may not use.
const NOT_COMPARED: &str = "A file cannot be compared.";

/// Shows the files that `arguments` name beside each other, once the left one is read. What goes wrong then is said in the status bar. An agent can use this
/// for files of its folders: their names decide here, and where they lead is looked up before anything is read (COMPARE-104).
///
/// # Errors
///
/// Returns why they cannot be compared: a path is missing or not a full one, an agent may not use a file, or both are the same.
fn compare_files(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let (left, right) = (path_argument(arguments, "leftPath")?, path_argument(arguments, "rightPath")?);
    let (origin, access, detection) = (CommandDispatcher::origin(app), FileAccess::now(app), SystemEncoding::detection(app));
    // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
    access.check(&left, None)?;
    access.check(&right, None)?;
    if is_same_path(&left, &right) {
        return Err("Both are the same file, so there is nothing to compare.".to_owned());
    }
    let reading = app.background_executor().spawn(async move {
        // What refuses an agent names no file.
        access.check_on_disk(&left).and_then(|()| access.check_on_disk(&right)).map_err(TextByReader::new)?;
        match TextFile::read_as(&left, detection) {
            Ok(earlier_text) => Ok(ComparisonWithFile { file: right, earlier_path: left, earlier_version: "".into(), earlier_text: earlier_text.into(), version: "".into() }),
            Err(error) => {
                tracing::warn!(%error, "a file to compare cannot be read");
                let message = format!("{} cannot be compared, because it cannot be read as text.", file_name(&left));
                // The name of a file that is closed to agents is not told to them with the reason, nor that of one that leads to such a place.
                let destination = PathDestination::of(&left);
                Err(TextByReader::new(message).or_without(vec![left], NOT_COMPARED).or_without_place(destination, NOT_COMPARED))
            }
        }
    });
    app.spawn(async move |task_context| {
        let read = reading.await;
        task_context.update(|updated| match read {
            Ok(comparison) => {
                if let Err(message) = CommandDispatcher::run_for(updated, origin, |origin_app| comparison.open_with_other_file(origin_app)) {
                    StatusMessage::set(updated, message);
                }
            }
            Err(message) => StatusMessage::set_by_reader(updated, message),
        });
    })
    .detach();
    Ok(())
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

/// Registers the command.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_comparing_files(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(COMPARE_FILES, "Compare Two Files").with_icon("compare").with_parameters(PARAMETERS).with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, command, Some(Rc::new(compare_files)))
}
