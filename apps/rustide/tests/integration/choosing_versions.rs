//! Integration tests for the question which of two versions of a file is kept, in the [`rustide::Workbench`]: when it comes, what it says, and what becomes of
//! both versions (FILECMD-043, QUESTION-040, QUESTION-041). The recycle bin of these tests is a folder of their own.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::VisualTestContext;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_platform::{
    fixtures::{SaveStep, recycle_bin_in},
    is_temporary_file,
};
use rustide_user_interface::RecycleBinInUse;
use serde_json::{Value, json};

use crate::{
    unfinished_saves::{Desk, Session},
    workbench::{open_window, read_state},
};

/// The kind of the question.
const KIND: &str = "files.choose-version";

/// The button that keeps the file.
const KEEP: &str = "Keep the File as It Is";

/// The button that takes the text of the save that was cut off.
const USE_SAVED: &str = "Use the Text That Was Being Saved";

/// The button that decides nothing.
const LATER: &str = "Decide Later";

/// What something else has written into the file since.
const PRESENT: &str = "somebody else's";

/// What the save that was cut off would have written, as [`Desk`] does it.
const SAVED: &str = "new";

/// The file with two versions.
const SHELF: &str = "Work/App/Shelf.cs";

/// Long enough for a question to come by itself.
const QUIET: Duration = Duration::from_secs(60);

/// What the recycle bin of a test is like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bin {
    /// It takes everything.
    Takes,
    /// It is there, and everything is too large for it.
    Refuses,
    /// There is none.
    Missing,
}

/// The workbench with its main window, after the solution of a [`Desk`] was opened.
struct Choice<'desk> {
    /// The files.
    desk: &'desk Desk,
    /// The workbench.
    session: Session,
    /// The main window, which is active.
    _window: VisualTestContext,
}

impl<'desk> Choice<'desk> {
    /// Opens the solution of `desk` with a recycle bin as `bin` says, and the main window. Nobody is asked yet.
    ///
    /// # Errors
    ///
    /// Returns why the solution or the window did not open.
    fn open(desk: &'desk Desk, bin: Bin) -> Result<Self, Box<dyn Error>> {
        let folder = desk.path("Trash");
        if bin == Bin::Missing {
            fs::write(&folder, "a file in its place")?;
        }
        let session = Session::open(desk.folder.path(), &[])?;
        session.context.update(|app| RecycleBinInUse::set(app, recycle_bin_in(&folder, (bin == Bin::Refuses).then_some(1))));
        let mut window = open_window(&session.context, &session.workbench).ok_or("the main window does not open")?;
        window.update(|main, _| main.activate_window());
        window.run_until_parked();
        Ok(Self { desk, session, _window: window })
    }

    /// Returns the open question once one is open, or nothing after a while in which the user does nothing.
    fn question(&self) -> Value {
        self.session.context.executor().advance_clock(QUIET);
        let open = self.session.wait_for(|session| {
            let question = read_state(&session.context, "shell.question");
            if is_absent(&question) { Vec::new() } else { vec![question] }
        });
        open.into_iter().next().unwrap_or_default()
    }

    /// Returns whether no question is open after the user has done nothing for long.
    fn is_nothing_asked(&self) -> bool {
        for _ in 0..3 {
            self.session.context.executor().advance_clock(QUIET);
            self.session.context.run_until_parked();
        }
        is_absent(&read_state(&self.session.context, "shell.question"))
    }

    /// Gives the answer whose button says `label` to the question `question`, for `origin`.
    fn answer_for(&self, origin: CommandOrigin, question: &Value, label: &str) -> CommandOutcome {
        let answers = question["answers"].as_array().cloned().unwrap_or_default();
        let id = answers.iter().find(|answer| answer["label"] == label).and_then(|answer| answer["id"].as_str()).unwrap_or_default().to_owned();
        self.session.run(origin, "window.answer-question", &[("question", &question["id"].to_string()), ("answer", &id)])
    }

    /// Gives that answer as the user does, and returns whether it was taken.
    fn answer(&self, question: &Value, label: &str) -> bool {
        self.answer_for(CommandOrigin::User, question, label) == CommandOutcome::Completed
    }

    /// Returns the text of the file `name` on the disk once it is `expected`, or whatever it is after a while.
    fn text_once(&self, name: &str, expected: &str) -> Option<String> {
        let path = self.desk.path(name);
        self.session.wait_for(|_| if is_text(&path, expected) { vec![()] } else { Vec::new() });
        fs::read_to_string(path).ok()
    }

    /// Returns the names of what is in the recycle bin, once something is.
    fn names_in_bin(&self) -> Vec<String> {
        self.session.wait_for(|_| self.desk.names_in("Trash/files"))
    }
}

/// Returns whether `question`, the state of the open question, says that there is none.
fn is_absent(question: &Value) -> bool {
    question.get("id").is_none_or(Value::is_null)
}

/// Returns whether the file at `path` holds `text`.
fn is_text(path: &Path, text: &str) -> bool {
    fs::read_to_string(path).is_ok_and(|known| known == text)
}

/// Writes the files with two versions of each of `names`, and returns them with the temporary files.
///
/// # Errors
///
/// Returns why the files could not be written.
fn desk_with_versions(names: &[&str]) -> Result<(Desk, Vec<PathBuf>), Box<dyn Error>> {
    let desk = Desk::new()?;
    let mut temporaries = Vec::new();
    for name in names {
        temporaries.push(desk.cut_off_in_saves(name, SaveStep::MarkedComplete)?);
        fs::write(desk.path(name), PRESENT)?;
    }
    Ok((desk, temporaries))
}

/// Covers FILECMD-043: what the dialog says, which answers it has, and that the safe one is the default.
#[test]
fn open_project_solution_when_a_file_has_two_versions_should_ask_which_one_is_kept() {
    // Arrange
    let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");

    // Act
    let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
    let question = choice.question();

    // Assert
    let field = |name: &str| question.pointer(name).cloned().unwrap_or_default();
    let expected = "Shelf.cs was being saved when Rustide was interrupted, and the file has been changed since. Which version do you want to keep?";
    assert_eq!((field("/kind"), field("/title"), field("/question")), (json!(KIND), json!("Unfinished Save"), json!(expected)));
    assert_eq!((field("/isUserOnly"), field("/causedBy"), field("/items")), (json!(true), json!("rustide"), json!([])));
    assert!(field("/note").as_str().is_some_and(|note| note.contains(rustide_platform::RecycleBin::name())), "{question}");
    let answers: Vec<_> =
        question["answers"].as_array().into_iter().flatten().map(|it| [it["label"].clone(), it["isDefault"].clone(), it["isWayOut"].clone()]).collect();
    assert_eq!(answers, [[json!(KEEP), json!(false), json!(false)], [json!(USE_SAVED), json!(false), json!(false)], [json!(LATER), json!(true), json!(true)]]);
    assert!(field("/comparison/path").as_str().is_some_and(|path| Path::new(path).ends_with("Shelf.cs")), "{question}");
    assert_eq!((field("/comparison/number"), field("/comparison/count")), (json!(1), json!(1)));
    for (side, heading, text) in [("left", "The file as it is now", PRESENT), ("right", "The text that was being saved", SAVED)] {
        assert!(field(&format!("/comparison/{side}/heading")).as_str().is_some_and(|shown| shown.starts_with(heading)), "{side}: {question}");
        assert_eq!(field(&format!("/comparison/rows/0/{side}")), text, "{side}");
    }
    assert!(is_text(&desk.path(SHELF), PRESENT) && temporaries.iter().all(|path| is_text(path, SAVED)), "asking changes nothing");
}

/// Covers FILECMD-043: the chosen version is the file, and the other one is in the recycle bin, which can bring it back beside the
/// file.
#[test]
fn answer_question_when_a_version_is_chosen_should_keep_it_and_recycle_the_other() {
    for (label, text, other) in [(KEEP, PRESENT, SAVED), (USE_SAVED, SAVED, PRESENT)] {
        // Arrange
        let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let path = desk.path(SHELF);
        let question = choice.question();

        // Act
        let is_taken = choice.answer(&question, label);

        // Assert
        assert!(is_taken, "{label}");
        assert_eq!(choice.text_once(SHELF, text).as_deref(), Some(text), "{label}");
        assert_eq!(choice.names_in_bin(), ["Shelf (not chosen).cs"], "{label}");
        assert!(is_text(&desk.path("Trash/files/Shelf (not chosen).cs"), other), "{label}");
        let info = fs::read_to_string(desk.path("Trash/info/Shelf (not chosen).cs.trashinfo")).unwrap_or_default();
        let place = info.lines().find_map(|line| line.strip_prefix("Path=")).unwrap_or_default().to_owned();
        assert!(place.contains("App") && !place.contains("saves"), "{label}: {info}");
        assert!(desk.names_in("Work/.rt/saves").is_empty(), "{label}: {:?}", desk.names_in("Work/.rt/saves"));
        assert!(choice.session.results_for(&path).iter().all(|(result, _)| result != "changed"), "{label}");
        assert!(choice.is_nothing_asked(), "{label}");
    }
}

/// Covers FILECMD-043: the solution opens with the file as it is, and a document of it that has no unsaved edits shows the chosen version afterwards.
#[test]
fn answer_question_when_the_file_is_open_should_show_the_chosen_version() {
    for (label, text) in [(KEEP, PRESENT), (USE_SAVED, SAVED)] {
        // Arrange
        let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let path = desk.path(SHELF);
        choice.session.open_file(&path);
        let before = choice.session.text_of(&path);
        let question = choice.question();

        // Act
        choice.answer(&question, label);

        // Assert
        let shown = choice.session.wait_for(|session| session.text_of(&path).filter(|known| known == text).into_iter().collect());
        assert_eq!((before.as_deref(), shown.as_slice()), (Some(PRESENT), [text.to_owned()].as_slice()), "{label}");
    }
}

/// Covers FILECMD-043: whoever decides later loses nothing, and is asked again when the solution is opened the next time, not before.
#[test]
fn answer_question_when_it_is_put_off_should_ask_again_the_next_time() {
    // Arrange
    let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
    for round in 0..2 {
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let question = choice.question();

        // Act
        let is_taken = choice.answer(&question, LATER);

        // Assert
        assert_eq!((question["kind"].as_str(), is_taken), (Some(KIND), true), "round {round}");
        assert!(choice.is_nothing_asked(), "round {round}");
        assert!(is_text(&desk.path(SHELF), PRESENT) && temporaries.iter().all(|path| is_text(path, SAVED)), "round {round}");
        assert_eq!(choice.session.results_for(&desk.path(SHELF)), [("changed".to_owned(), temporaries.first().cloned().unwrap_or_default())]);
    }
    assert!(desk.names_in("Trash/files").is_empty(), "nothing was given up");
}

/// Covers FILECMD-043 and QUESTION-041: each file has a question of its own, which says which one it is, and an answer is for that file alone.
#[test]
fn answer_question_when_several_files_have_two_versions_should_go_on_with_the_next_one() {
    // Arrange
    let names = [SHELF, "Work/App/Drawer.cs", "Work/App/Deep/Down/Cupboard.cs"];
    let (desk, _temporaries) = desk_with_versions(&names).expect("the files can be written");
    let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
    let mut asked = Vec::new();

    for (number, label) in [(1, KEEP), (2, USE_SAVED), (3, LATER)] {
        // Act
        let question = choice.question();
        let is_taken = choice.answer(&question, label);

        // Assert
        let comparison = &question["comparison"];
        assert_eq!((&comparison["number"], &comparison["count"]), (&json!(number), &json!(3)), "{question}");
        assert!(is_taken, "{number}");
        let path = PathBuf::from(comparison["path"].as_str().unwrap_or_default());
        let expected = if label == USE_SAVED { SAVED } else { PRESENT };
        choice.session.wait_for(|_| if is_text(&path, expected) { vec![()] } else { Vec::new() });
        assert!(is_text(&path, expected), "{number}: {}", path.display());
        asked.push(path.file_name().map_or_default(|name| name.to_string_lossy().into_owned()));
    }
    asked.sort();
    assert_eq!(asked, ["Cupboard.cs", "Drawer.cs", "Shelf.cs"]);
    assert!(choice.is_nothing_asked());
}

/// Covers FILECMD-043: what cannot go to the recycle bin is kept under a temporary name, the pane "Files" names it, and nobody is asked again. Where there is
/// no recycle bin the note says so before.
#[test]
fn answer_question_when_the_recycle_bin_does_not_take_the_other_version_should_keep_and_name_it() {
    for (bin, label, text, other) in [
        (Bin::Missing, KEEP, PRESENT, SAVED),
        (Bin::Missing, USE_SAVED, SAVED, PRESENT),
        (Bin::Refuses, KEEP, PRESENT, SAVED),
        (Bin::Refuses, USE_SAVED, SAVED, PRESENT),
    ] {
        // Arrange
        let case = format!("{bin:?}, {label}");
        let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, bin).expect("the solution opens");
        let question = choice.question();

        // Act
        let is_taken = choice.answer(&question, label);

        // Assert
        assert!(is_taken, "{case}");
        assert_eq!(choice.text_once(SHELF, text).as_deref(), Some(text), "{case}");
        let kept: Vec<PathBuf> = choice.session.wait_for(|_| {
            let places = ["Work/.rt/saves", "Work/App"].into_iter().flat_map(|folder| desk.names_in(folder).into_iter().map(move |name| (folder, name)));
            places.map(|(folder, name)| desk.path(folder).join(name)).filter(|path| is_temporary_file(path) && is_text(path, other)).collect()
        });
        let [path] = kept.as_slice() else { panic!("{case}: {kept:?}") };
        assert!(!choice.session.output_about(path).is_empty(), "{case}: the pane does not name it");
        assert!(desk.names_in("Work/App").iter().all(|name| !name.contains("not chosen")), "{case}");
        assert!(choice.is_nothing_asked(), "{case}");
        drop(choice);
        let next = Choice::open(&desk, Bin::Takes).expect("the solution opens again");
        assert!(next.is_nothing_asked(), "{case}: asked again");
        assert!(is_text(path, other), "{case}: it is gone");
    }
}

/// Covers FILECMD-043: the note tells before whether there is a recycle bin.
#[test]
fn open_project_solution_when_there_is_no_recycle_bin_should_say_so_in_the_note() {
    // Arrange
    let notes = [Bin::Takes, Bin::Missing].map(|bin| {
        let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, bin).expect("the solution opens");

        // Act
        choice.question()["note"].as_str().map(str::to_owned)
    });

    // Assert
    assert!(notes.iter().all(Option::is_some) && notes[0] != notes[1], "{notes:?}");
}

/// Covers FILECMD-043 and QUESTION-022: when a version has changed while the dialog was open, nothing is done, and the question shows what is true now.
#[test]
fn answer_question_when_the_file_has_changed_meanwhile_should_ask_anew() {
    for label in [KEEP, USE_SAVED] {
        // Arrange
        let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let first = choice.question();
        fs::write(desk.path(SHELF), "changed once more").expect("the file can be written");

        // Act
        choice.answer(&first, label);
        let second = choice.question();

        // Assert
        assert!(second["kind"] == KIND && second["id"] != first["id"], "{label}: {second}");
        assert_eq!(second.pointer("/comparison/rows/0/left"), Some(&json!("changed once more")), "{label}");
        assert!(is_text(&desk.path(SHELF), "changed once more") && temporaries.iter().all(|path| is_text(path, SAVED)), "{label}");
        assert!(desk.names_in("Trash/files").is_empty(), "{label}");
    }
}

/// Covers FILECMD-043: when both versions are equal by the time the question would come, or when it is answered, the save is finished and nobody is asked.
#[test]
fn answer_question_when_both_versions_are_equal_by_then_should_finish_the_save() {
    for is_open_before in [false, true] {
        // Arrange
        let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let question = if is_open_before { choice.question() } else { Value::Null };
        fs::write(desk.path(SHELF), SAVED).expect("the file can be written");

        // Act
        if is_open_before {
            choice.answer(&question, KEEP);
        }

        // Assert
        assert!(choice.is_nothing_asked(), "{is_open_before}");
        let is_done = choice.session.wait_for(|_| if temporaries.iter().any(|path| path.exists()) { Vec::new() } else { vec![()] });
        assert!(!is_done.is_empty(), "{is_open_before}: the temporary file is left");
        assert!(is_text(&desk.path(SHELF), SAVED), "{is_open_before}");
        assert!(desk.names_in("Trash/files").is_empty(), "{is_open_before}: nothing was given up");
    }
}

/// Covers FILECMD-043: edits that are not saved are never replaced. The chosen version goes to the disk.
#[test]
fn answer_question_when_the_document_has_unsaved_edits_should_leave_them() {
    for (label, text) in [(KEEP, PRESENT), (USE_SAVED, SAVED)] {
        // Arrange
        let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
        let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
        let path = desk.path(SHELF);
        choice.session.open_file(&path);
        choice.session.run(CommandOrigin::User, "editor.insert-text", &[("text", "my edit, not ")]);
        let edited = choice.session.text_of(&path);
        let question = choice.question();

        // Act
        choice.answer(&question, label);

        // Assert
        assert_eq!(choice.text_once(SHELF, text).as_deref(), Some(text), "{label}");
        assert_eq!(choice.names_in_bin(), ["Shelf (not chosen).cs"], "{label}");
        assert!(edited.as_deref().is_some_and(|known| known.starts_with("my edit")), "{label}: {edited:?}");
        assert_eq!(choice.session.text_of(&path), edited, "{label}");
    }
}

/// Covers FILECMD-043 and QUESTION-066: no agent decides, not even to decide later.
#[test]
fn answer_question_when_an_agent_answers_should_refuse() {
    // Arrange
    let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
    let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
    let question = choice.question();

    for label in [KEEP, USE_SAVED, LATER] {
        // Act
        let outcome = choice.answer_for(CommandOrigin::Agent(None), &question, label);

        // Assert
        assert_ne!(outcome, CommandOutcome::Completed, "{label}");
        assert_eq!(read_state(&choice.session.context, "shell.question")["id"], question["id"], "{label}");
    }
    assert!(is_text(&desk.path(SHELF), PRESENT) && temporaries.iter().all(|path| is_text(path, SAVED)));
}

/// Covers FILECMD-043 and QUESTION-043: without a window nobody is asked, and agents go on reading that a decision is open.
#[test]
fn open_project_solution_when_there_is_no_window_should_not_ask() {
    // Arrange
    let (desk, temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");

    // Act
    let session = Session::open(desk.folder.path(), &[]).expect("the solution opens");
    session.context.executor().advance_clock(QUIET);
    session.context.run_until_parked();

    // Assert
    assert!(is_absent(&read_state(&session.context, "shell.question")));
    assert_eq!(session.results_for(&desk.path(SHELF)), [("changed".to_owned(), temporaries.first().cloned().unwrap_or_default())]);
}

/// Covers FILECMD-043: what is no text is not compared, and can be chosen all the same.
#[test]
fn answer_question_when_a_version_is_no_text_should_say_why_and_keep_the_choice() {
    // Arrange
    let (desk, _temporaries) = desk_with_versions(&[SHELF]).expect("the files can be written");
    fs::write(desk.path(SHELF), [0xFF, 0x00, 0xFF]).expect("the file can be written");
    let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");

    // Act
    let question = choice.question();

    // Assert
    let left = &question["comparison"]["left"];
    assert!(left["reason"].as_str().is_some_and(|reason| !reason.is_empty()), "{question}");
    assert_eq!((&left["size"], &question["comparison"]["rowCount"]), (&json!(3), &json!(0)));
    assert!(choice.answer(&question, USE_SAVED));
    assert_eq!(choice.text_once(SHELF, SAVED).as_deref(), Some(SAVED));
    assert_eq!(choice.names_in_bin(), ["Shelf (not chosen).cs"]);
    assert_eq!(fs::read(desk.path("Trash/files/Shelf (not chosen).cs")).ok(), Some(vec![0xFF, 0x00, 0xFF]));
}

/// Covers FILECMD-042 and FILECMD-043: a file that is opened by itself, in no solution, is asked about too.
#[test]
fn open_file_when_it_is_in_no_solution_should_ask_which_version_is_kept() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let choice = Choice::open(&desk, Bin::Takes).expect("the solution opens");
    let name = "Elsewhere/notes.txt";
    desk.cut_off(name, SaveStep::MarkedComplete).expect("the save starts");
    fs::write(desk.path(name), PRESENT).expect("the file can be written");

    // Act
    choice.session.open_file(&desk.path(name));
    let question = choice.question();

    // Assert
    assert_eq!(question["kind"], KIND, "{question}");
    assert!(choice.answer(&question, USE_SAVED));
    assert_eq!(choice.text_once(name, SAVED).as_deref(), Some(SAVED));
    assert_eq!(choice.names_in_bin(), ["notes (not chosen).txt"]);
}
