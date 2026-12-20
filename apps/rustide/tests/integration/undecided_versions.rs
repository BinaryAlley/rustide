//! Integration tests for what happens around the question which of two versions of a file is kept: the solution is closed while it is open, the choice cannot
//! be carried out, and the comparison is used without the mouse (FILECMD-043). The recycle bin of these tests is a folder of their own.

use std::{error::Error, fs, time::Duration};

use gpui::{TestAppContext, VisualTestContext};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_platform::fixtures::{SaveStep, recycle_bin_in};
use rustide_user_interface::RecycleBinInUse;
use serde_json::Value;

use crate::{
    unfinished_saves::{Desk, Session},
    workbench::{open_window, read_state},
};

/// The state of the open question.
const QUESTION: &str = "shell.question";

/// The file with two versions.
const SHELF: &str = "Work/App/Shelf.cs";

/// Long enough for a question to come by itself.
const QUIET: Duration = Duration::from_secs(60);

/// Opens the solution of `desk`, whose file [`SHELF`] gets the two versions `present` and "new", and waits for the question.
///
/// # Errors
///
/// Returns why that was not possible.
fn open_with_question(desk: &Desk, present: &str) -> Result<(Session, VisualTestContext, Value), Box<dyn Error>> {
    desk.cut_off_in_saves(SHELF, SaveStep::MarkedComplete)?;
    fs::write(desk.path(SHELF), present)?;
    let session = Session::open(desk.folder.path(), &[])?;
    session.context.update(|app| RecycleBinInUse::set(app, recycle_bin_in(&desk.path("Trash"), None)));
    let mut window = open_window(&session.context, &session.workbench).ok_or("the main window does not open")?;
    window.update(|main, _| main.activate_window());
    window.run_until_parked();
    session.context.executor().advance_clock(QUIET);
    let asked = session.wait_for(|waiting| Some(read_state(&waiting.context, QUESTION)).filter(|question| !question["id"].is_null()).into_iter().collect());
    let question = asked.into_iter().next().ok_or("nothing was asked")?;
    Ok((session, window, question))
}

/// Returns whether a question is open in `context` after a while in which nobody does anything.
fn is_asked(context: &TestAppContext) -> bool {
    context.executor().advance_clock(QUIET);
    context.run_until_parked();
    read_state(context, QUESTION).get("id").is_some_and(|id| !id.is_null())
}

/// Closing the solution takes the question back, which decides nothing.
#[test]
fn close_solution_when_the_question_is_open_should_take_it_back_and_leave_both_versions() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let (session, _window, _question) = open_with_question(&desk, "somebody else's").expect("the question comes");

    // Act
    let closed = session.run(CommandOrigin::Rustide, "file.close-solution", &[]);

    // Assert
    assert_eq!((closed, is_asked(&session.context)), (CommandOutcome::Completed, false));
    assert_eq!(fs::read_to_string(desk.path(SHELF)).ok().as_deref(), Some("somebody else's"));
    assert_eq!(desk.names_in("Work/.rt/saves").len(), 1);
    assert_eq!(desk.names_in("Trash/files"), Vec::<String>::new());
}

/// A choice that cannot be carried out loses nothing, is told, and is not asked about again before the next time.
#[test]
fn answer_question_when_the_file_cannot_be_written_should_say_so_and_keep_both_versions() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let (session, _window, question) = open_with_question(&desk, "somebody else's").expect("the question comes");
    let path = desk.path(SHELF);
    let writable = fs::metadata(&path).expect("the file is there").permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the file can be protected");

    // Act
    let answered = session.run(CommandOrigin::User, "window.answer-question", &[("question", &question["id"].to_string()), ("answer", "use-saved-text")]);

    // Assert
    let told = session.wait_for(|waiting| waiting.output_about(&path).into_iter().filter(|line| line.contains("could not be taken")).collect());
    let is_asked_again = is_asked(&session.context);
    fs::set_permissions(&path, writable).expect("the file can be deleted again");
    assert_eq!((answered, told.len(), is_asked_again), (CommandOutcome::Completed, 1, false));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("somebody else's"));
    assert_eq!(desk.names_in("Work/.rt/saves").len(), 1);
    assert_eq!(desk.names_in("Work/App").iter().filter(|name| name.contains("not chosen")).count(), 0);
}
