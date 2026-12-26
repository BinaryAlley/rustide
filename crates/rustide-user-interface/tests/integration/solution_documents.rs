//! Integration tests for `SolutionDocuments`: the documents that were open with a solution come back with it (specs/shell/solution-folder-state.md).

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::AppContext as _;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandOrigin};
use rustide_user_interface::{
    ANSWER_QUESTION, ChangedFilesHook, CommandDispatcher, DocumentEntry, NavigationService, OPEN_FILE, REOPEN_DOCUMENTS, Setting, SolutionState, StatusMessage,
    exit_rustide, register_changed_files,
};
use rustide_workspace::{RememberedDocuments, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    remembering_document_view::RememberingDocumentView,
    reopening_shell::{ReopeningShell, place_at, remember, remembered},
};

/// Whether new tabs go to the right of all others (DOCWELL-004).
const INSERT_NEW_TABS_TO_THE_RIGHT: Setting<bool> =
    Setting { name: "document-well.insert-new-tabs-to-the-right", default: false, description: "Where the tab of a new document goes." };

/// Returns a solution and the paths of `names`, which are files in its folder.
fn shop<const COUNT: usize>(names: [&str; COUNT]) -> (SolutionOnDisk, [PathBuf; COUNT]) {
    let files = SolutionOnDisk::new();
    let paths = names.map(|name| files.write(&format!("Shop/{name}"), "one\ntwo\nthree\n"));
    (files, paths)
}

/// Returns a Rustide that has opened `files`, and with it the documents that are remembered.
fn opened(files: &SolutionOnDisk) -> ReopeningShell {
    let shell = ReopeningShell::new(files);
    shell.open_solution(files);
    shell
}

/// Returns `names` as the shell tells them.
fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Covers SOLSTATE-020, SOLSTATE-021 and SOLSTATE-028: the order, the pinned tabs, the active document, the places and the order of use are as they were, after
/// closing the solution in the same Rustide and after a restart.
#[test]
fn open_when_the_solution_was_closed_with_documents_should_bring_them_back_as_they_were() {
    // Arrange
    let (files, [first, second, third, fourth]) = shop(["A.cs", "B.cs", "C.cs", "D.cs"]);
    let shell = opened(&files);
    shell.open(&[&first, &second, &third, &fourth]);
    shell.change_well(|well, context| well.toggle_pinned(&second, context).expect("it is open"));
    shell.change_well(|well, context| well.move_tab(&first, 1, context).expect("it is open"));
    shell.open(&[&first, &third]);
    shell.change_view(&third, |view| view.place = Some(place_at(7)));
    shell.change_view(&first, |view| view.place = Some(place_at(2)));
    let before = shell.tabs();
    shell.close_solution();

    // Act
    let restarted = opened(&files);

    // Assert
    assert_eq!(before, (names(&["*B.cs", "A.cs", "D.cs", "C.cs"]), "C.cs".to_owned()));
    assert_eq!(restarted.tabs(), before);
    assert_eq!([&first, &second, &third].map(|path| restarted.place(path)), [Some(place_at(2)), None, Some(place_at(7))]);
    let mut order_of_use = Vec::new();
    for path in [&third, &first, &fourth, &second] {
        order_of_use.push(restarted.tabs().1);
        restarted.change_well(|well, context| well.close(path, context).expect("it is open"));
    }
    assert_eq!(order_of_use, names(&["C.cs", "A.cs", "D.cs", "B.cs"]));
}

/// Covers DOCWELL-054: the preview does not come back, and the others do.
#[test]
fn open_when_a_preview_was_open_should_bring_back_only_the_others() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let shell = opened(&files);
    shell.open(&[&first]);
    shell.context.update(|app| {
        let arguments = CommandArguments::default().with("path", second.to_string_lossy()).with("preview", "true");
        CommandDispatcher::run(OPEN_FILE, &arguments, app)
    });
    let before = shell.tabs();
    shell.close_solution();

    // Act
    let restarted = opened(&files);

    // Assert
    assert_eq!(before, (names(&["A.cs", "B.cs"]), "B.cs".to_owned()));
    assert_eq!(restarted.tabs(), (names(&["A.cs"]), "A.cs".to_owned()));
}

/// Covers SOLSTATE-022: all tabs are there although only the active document was read; the others follow a few at a time, and one that is chosen is next.
#[test]
fn open_when_hundreds_of_documents_come_back_should_read_the_one_on_screen_first() {
    // Arrange
    let files = SolutionOnDisk::new();
    let paths: Vec<PathBuf> = (0..300).map(|number| files.write(&format!("Shop/Document{number}.cs"), "")).collect();
    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    remember(&files, &paths);
    let shell = ReopeningShell::new(&files);
    shell.readings.borrow_mut().lasts = true;

    // Act
    shell.open_solution(&files);

    // Assert
    let begun = || shell.readings.borrow().begun.clone();
    assert_eq!(shell.tabs().0.len(), 300);
    assert_eq!(begun(), [paths[0]]);
    shell.open(&[paths[250]]);
    assert_eq!(begun(), [paths[0], paths[250]], "the chosen one is next");
    shell.end_reading(paths[250]);
    assert_eq!(begun().len(), 2 + 3, "a few follow, with the one that is still being read");
    shell.end_reading(paths[0]);
    assert_eq!(begun().len(), 2 + 4);
    assert_eq!(begun()[2..], paths[1..5]);
}

/// Covers SOLSTATE-022 for a solution that is closed again at once: nothing else is read, and what is remembered stays complete with its places.
#[test]
fn close_when_the_documents_are_not_read_yet_should_remember_their_places() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let shell = opened(&files);
    shell.open(&[&second, &first]);
    shell.change_view(&second, |view| view.place = Some(place_at(5)));
    shell.close_solution();
    let before = RememberedDocuments::read(&files.state_folder());
    let restarted = ReopeningShell::new(&files);
    restarted.readings.borrow_mut().lasts = true;
    restarted.open_solution(&files);

    // Act
    restarted.close_solution();

    // Assert
    assert_eq!(restarted.readings.borrow().begun, [first]);
    assert!(before.is_some());
    assert_eq!(RememberedDocuments::read(&files.state_folder()), before);
}

/// Covers SOLSTATE-024 for a document that is opened before it is known that none comes back: it is remembered without another change.
#[test]
fn open_when_a_document_is_opened_before_the_others_are_known_should_remember_it_soon() {
    // Arrange
    let (files, [path]) = shop(["A.cs"]);
    let shell = ReopeningShell::new(&files);
    shell.begin_opening(&files);
    shell.open(&[&path]);

    // Act
    shell.pass(10);

    // Assert
    assert_eq!(remembered(&files), ["A.cs"]);
}

/// Covers SOLSTATE-023 and SOLSTATE-028: files that are gone are left out, told once with their name or their number, and then forgotten. When the active one
/// is among them, the one used before it is active.
#[test]
fn open_when_files_are_gone_should_leave_them_out_and_say_so_once() {
    for (gone, message) in [(&["B.cs"][..], "B.cs no longer exists."), (&["A.cs", "B.cs", "D.cs"], "3 files that were open no longer exist.")] {
        // Arrange
        let (files, paths) = shop(["A.cs", "B.cs", "C.cs", "D.cs"]);
        remember(&files, &paths.each_ref().map(PathBuf::as_path));
        for name in gone {
            fs::remove_file(files.path(&format!("Shop/{name}"))).expect("the file can be removed");
        }

        // Act
        let shell = opened(&files);

        // Assert
        let left = names(&["A.cs", "B.cs", "C.cs", "D.cs"]).into_iter().filter(|name| !gone.contains(&name.as_str())).collect::<Vec<_>>();
        assert_eq!(shell.tabs(), (left.clone(), left[0].clone()), "gone: {gone:?}");
        assert_eq!(shell.status(), message);
        shell.close_solution();
        assert_eq!(remembered(&files), left);
        let again = opened(&files);
        assert_eq!(again.status(), "Ready");
    }
}

/// Covers SOLSTATE-023: a file on a drive that is not there is left out without a word, and stays remembered until the solution is closed with other documents.
#[cfg(windows)]
#[test]
fn open_when_a_drive_is_not_there_should_remember_its_file_until_other_documents_are_open() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let drive = ('D'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\"))).find(|root| !root.exists()).expect("a letter is free");
    let away = drive.join("Away.cs");
    remember(&files, &[&first, &away]);

    // Act
    let shell = opened(&files);

    // Assert
    assert_eq!(shell.tabs().0, names(&["A.cs"]));
    assert_eq!(shell.status(), "Ready");
    shell.open(&[&first]);
    shell.pass(10);
    assert_eq!(remembered(&files), names(&["A.cs", "Away.cs"]), "while the solution is open");
    shell.close_solution();
    assert_eq!(remembered(&files), names(&["A.cs", "Away.cs"]), "closed with the same documents");
    let again = opened(&files);
    again.open(&[&second]);
    again.pass(10);
    assert_eq!(remembered(&files), names(&["B.cs", "A.cs", "Away.cs"]), "it can still come back");
    again.close_solution();
    assert_eq!(remembered(&files), names(&["B.cs", "A.cs"]), "closed with others");
}

/// Covers the edge case of SOLSTATE-023 of a file that is no text any more: its tab goes, and the status bar says so.
#[test]
fn open_when_a_file_cannot_be_shown_should_close_it_and_say_so() {
    for (no_text, message) in [(&["B.cs"][..], "B.cs can no longer be shown."), (&["A.cs", "B.cs"], "2 files that were open can no longer be shown.")] {
        // Arrange
        let (files, paths) = shop(["A.cs", "B.cs", "C.cs"]);
        remember(&files, &paths.each_ref().map(PathBuf::as_path));
        let shell = ReopeningShell::new(&files);
        shell.readings.borrow_mut().no_text = no_text.to_vec();

        // Act
        shell.open_solution(&files);

        // Assert
        assert_eq!(shell.tabs().0.len(), 3 - no_text.len(), "no text: {no_text:?}");
        assert_eq!(shell.status(), message);
        shell.close_solution();
        assert_eq!(remembered(&files).len(), 3 - no_text.len());
    }
}

/// Covers SOLSTATE-023 and SOLSTATE-028 for a file that no editor shows any more: it is left out and told to people, and to an agent only when it lies in one
/// of its folders, also by where its path leads.
#[test]
fn open_when_no_editor_shows_a_file_any_more_should_tell_an_agent_of_those_in_its_folders() {
    for (is_link, is_told) in [(false, true), (true, false)] {
        // Arrange
        let (files, [first]) = shop(["A.cs"]);
        files.write("Outside/Plan.unshown", "one\n");
        let lost = if is_link {
            files.link_folder("Shop/Linked", "Outside");
            files.path("Shop/Linked/Plan.unshown")
        } else {
            files.write("Shop/Plan.unshown", "one\n")
        };
        remember(&files, &[&first, &lost]);
        let shell = ReopeningShell::new(&files);

        // Act
        shell.open_solution(&files);

        // Assert
        let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));
        let told = shell.context.update(|app| CommandDispatcher::run_for(app, agent, |reader| StatusMessage::text_for_reader(reader).to_string()));
        assert_eq!(shell.tabs().0, names(&["A.cs"]), "link: {is_link}");
        assert_eq!(shell.status(), "Plan.unshown can no longer be shown.");
        assert_eq!(told.contains("Plan.unshown"), is_told, "link: {is_link}, told: {told}");
    }
}

/// Covers SOLSTATE-024: each kind of change is written within ten seconds, and moving the caret alone is not.
#[test]
fn change_when_the_solution_is_open_should_be_written_within_ten_seconds() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let shell = opened(&files);
    let kept = || {
        shell.pass(10);
        let documents = RememberedDocuments::read(&files.state_folder()).unwrap_or_default().documents;
        documents.into_iter().map(|document| (document.path, document.is_pinned, document.recency, document.place)).collect::<Vec<_>>()
    };

    // Act and Assert
    shell.open(&[&second, &first]);
    assert_eq!(kept(), [(first.clone(), false, 0, None), (second.clone(), false, 1, None)], "opened");
    shell.change_view(&first, |view| view.place = Some(place_at(4)));
    assert_eq!(kept()[0].3, None, "a caret that moved waits for something else");
    shell.open(&[&second]);
    assert_eq!(kept(), [(first.clone(), false, 1, Some(place_at(4))), (second.clone(), false, 0, None)], "activated, with the caret that moved before");
    shell.change_well(|well, context| well.move_tab(&second, 0, context).expect("it is open"));
    assert_eq!(kept()[0].0, second, "moved");
    shell.change_well(|well, context| well.toggle_pinned(&first, context).expect("it is open"));
    assert_eq!(kept()[0], (first.clone(), true, 1, Some(place_at(4))), "pinned");
    shell.change_well(|well, context| well.close(&first, context).expect("it is open"));
    assert_eq!(kept(), [(second.clone(), false, 0, None)], "closed");
    shell.change_well(|well, context| well.close(&second, context).expect("it is open"));
    assert_eq!(kept(), [], "nothing is open");
}

/// Covers SOLSTATE-024: what is open when Rustide exits is remembered without waiting.
#[test]
fn exit_when_a_solution_is_open_should_remember_its_documents() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let shell = opened(&files);
    shell.open(&[&second, &first]);
    shell.change_view(&second, |view| view.place = Some(place_at(9)));

    // Act
    shell.context.update(exit_rustide);
    shell.settle();

    // Assert
    let documents = RememberedDocuments::read(&files.state_folder()).unwrap_or_default().documents;
    assert_eq!(documents.iter().map(|document| (&document.path, document.place.clone())).collect::<Vec<_>>(), [(&first, None), (&second, Some(place_at(9)))]);
}

/// Covers SOLSTATE-004 and SOLSTATE-025: a document without a file is not remembered, and for it alone nothing is created.
#[test]
fn close_when_only_a_document_without_a_file_is_open_should_remember_nothing() {
    // Arrange
    let (files, []) = shop([]);
    let shell = opened(&files);
    shell.context.update(|app| {
        let view = app.new(|context| RememberingDocumentView::without_file("rustide:changes", context));
        let entry = DocumentEntry::new(&view, app);
        shell.documents.update(app, |well, context| well.open(entry, context));
    });

    // Act
    shell.pass(10);
    shell.close_solution();

    // Assert
    assert_eq!(remembered(&files), names(&[]));
    assert!(!files.path("Shop/.rt").exists());
}

/// Covers SOLSTATE-026: a document that the user opens meanwhile stays the active one, and nothing of this is in the navigation history.
#[test]
fn open_when_the_user_opens_a_document_meanwhile_should_leave_it_active() {
    // Arrange
    let (files, [first, second, third]) = shop(["A.cs", "B.cs", "C.cs"]);
    remember(&files, &[&first, &second]);
    let shell = ReopeningShell::new(&files);
    shell.begin_opening(&files);

    // Act
    shell.open(&[&third]);

    // Assert
    assert_eq!(shell.tabs(), (names(&["C.cs", "A.cs", "B.cs"]), "C.cs".to_owned()));
    shell.change_well(|well, context| well.close(&third, context).expect("it is open"));
    assert_eq!(shell.tabs().1, "A.cs", "the one that was active is the one used before it");
}

/// Covers SOLSTATE-026: coming back leaves no place to go back to.
#[test]
fn open_when_documents_come_back_should_leave_the_navigation_history_empty() {
    // Arrange
    let (files, paths) = shop(["A.cs", "B.cs", "C.cs"]);
    remember(&files, &paths.each_ref().map(PathBuf::as_path));

    // Act
    let shell = opened(&files);

    // Assert
    assert_eq!(shell.tabs().0.len(), 3);
    assert!(shell.context.read(|app| NavigationService::global(app).is_some()));
    let history = shell.state("shell.navigation-history");
    assert_eq!(history.get("rows").and_then(Value::as_array).map(Vec::len), Some(0), "history: {history}");
}

/// Covers SOLSTATE-027: documents outside the solution's folder come back too when the user opens the solution.
#[test]
fn open_when_a_document_is_outside_the_folder_should_bring_it_back() {
    // Arrange
    let (files, [inside]) = shop(["A.cs"]);
    let outside = files.write("Elsewhere/Notes.cs", "");
    let shell = opened(&files);
    shell.open(&[&inside, &outside]);
    shell.close_solution();

    // Act
    let restarted = opened(&files);

    // Assert
    assert_eq!(restarted.tabs(), (names(&["Notes.cs", "A.cs"]), "Notes.cs".to_owned()));
}

/// Covers SOLSTATE-027 and SOLSTATE-031: the documents in its folders come back for an agent that opens the solution, and what the user has is not lost by
/// what is open then.
#[test]
fn open_when_an_agent_opens_the_solution_should_bring_back_those_in_its_folders_and_leave_what_is_remembered() {
    // Arrange
    let (files, [first, second, third]) = shop(["A.cs", "B.cs", "C.cs"]);
    let outside = files.write("Outside/Plan.cs", "one\n");
    remember(&files, &[&first, &outside, &second]);
    let shell = ReopeningShell::new(&files);

    // Act
    shell.open_solution_as_agent(&files);

    // Assert
    assert_eq!(shell.tabs(), (names(&["A.cs", "B.cs"]), "A.cs".to_owned()));
    assert!(!shell.readings.borrow().begun.contains(&outside));
    shell.open(&[&third]);
    shell.pass(10);
    shell.close_solution();
    assert_eq!(remembered(&files), names(&["A.cs", "Plan.cs", "B.cs"]));
}

/// Covers SOLSTATE-023 with SOLSTATE-031: when an agent has opened the solution, the message about a file that is gone comes also when documents that were
/// still being read are closed, and does not wait for them forever.
#[test]
fn close_when_an_agent_opened_the_solution_and_documents_are_still_read_should_tell_of_the_file_that_is_gone() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first, &second, &files.path("Shop/Gone.cs")]);
    let shell = ReopeningShell::new(&files);
    shell.readings.borrow_mut().lasts = true;
    shell.open_solution_as_agent(&files);
    let before = shell.status();

    // Act
    for path in [&first, &second] {
        shell.change_well(|well, context| well.close(path, context).expect("it is open"));
    }

    // Assert
    assert_ne!(before, "Gone.cs no longer exists.");
    assert_eq!(shell.status(), "Gone.cs no longer exists.");
}

/// Covers SOLSTATE-029: documents that only stayed open from before do not belong to the next solution; one that is used with it does, and so does one inside
/// its folder.
#[test]
fn close_when_documents_of_another_solution_are_still_open_should_remember_only_its_own() {
    // Arrange
    let (first, [cart, order]) = shop(["Cart.cs", "Order.cs"]);
    let (second, [game]) = shop(["Game.cs"]);
    let shell = opened(&first);
    shell.context.update(|app| SolutionState::start(app, Some(second.key_folder())));
    shell.open(&[&cart, &order, &game]);

    // Act
    shell.open_solution(&second);
    shell.close_solution();
    let when_nothing_was_used = remembered(&second);
    shell.open_solution(&second);
    shell.open(&[&cart]);
    shell.close_solution();

    // Assert
    assert_eq!(when_nothing_was_used, names(&["Game.cs"]));
    assert_eq!(remembered(&second), names(&["Cart.cs", "Game.cs"]));
}

/// Covers SOLSTATE-030: what is open already stands where new tabs go, keeps its content, and takes its remembered place when it was remembered.
#[test]
fn open_when_documents_are_open_already_should_put_them_beside_those_that_come_back() {
    for (is_to_the_right, expected) in [(false, ["*P.cs", "*B.cs", "X.cs", "A.cs", "C.cs"]), (true, ["*B.cs", "*P.cs", "A.cs", "C.cs", "X.cs"])] {
        // Arrange
        let (files, [first, second, third]) = shop(["A.cs", "B.cs", "C.cs"]);
        let [other, pinned] = ["X.cs", "P.cs"].map(|name| files.write(&format!("Elsewhere/{name}"), ""));
        let earlier = opened(&files);
        earlier.open(&[&third, &second, &first]);
        earlier.change_well(|well, context| well.toggle_pinned(&second, context).expect("it is open"));
        earlier.change_view(&third, |view| view.place = Some(place_at(8)));
        earlier.close_solution();
        let shell = ReopeningShell::new(&files);
        shell.set(&INSERT_NEW_TABS_TO_THE_RIGHT, is_to_the_right);
        shell.open(&[&third, &other, &pinned]);
        shell.change_well(|well, context| well.toggle_pinned(&pinned, context).expect("it is open"));
        shell.change_view(&third, |view| {
            view.place = Some(place_at(1));
            view.is_dirty = true;
        });

        // Act
        shell.open_solution(&files);

        // Assert
        assert_eq!(shell.tabs(), (names(&expected), "A.cs".to_owned()), "to the right: {is_to_the_right}");
        assert_eq!(shell.place(&third), Some(place_at(1)), "its place does not change");
        assert_eq!(shell.readings.borrow().begun.iter().filter(|path| **path == third).count(), 1, "it is not read again");
    }
}

/// Covers SOLSTATE-031: a solution that is closed or replaced before its documents were there leaves what is remembered.
#[test]
fn close_when_the_documents_did_not_come_back_yet_should_leave_what_is_remembered() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first, &second]);
    let shell = ReopeningShell::new(&files);
    shell.begin_opening(&files);
    while shell.solution.read_with(&shell.context, |solution, _| solution.session().is_none()) {
        assert!(shell.context.executor().tick(), "the solution is read before everything is done");
    }

    // Act
    shell.close_solution();

    // Assert
    assert_eq!(shell.tabs().0, names(&[]), "they do not come back into the next solution");
    assert_eq!(remembered(&files), names(&["A.cs", "B.cs"]));
}

/// Covers SOLSTATE-050: while the setting is off nothing comes back, but what is open is still remembered, so that it is of use at once.
#[test]
fn open_when_the_setting_is_off_should_bring_nothing_back_and_go_on_remembering() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first]);
    let shell = ReopeningShell::new(&files);
    shell.set(&REOPEN_DOCUMENTS, false);

    // Act
    shell.open_solution(&files);

    // Assert
    assert_eq!(shell.tabs().0, names(&[]));
    shell.open(&[&second]);
    shell.close_solution();
    shell.change_well(|well, context| well.close(&second, context).expect("it is open"));
    shell.set(&REOPEN_DOCUMENTS, true);
    shell.open_solution(&files);
    assert_eq!(shell.tabs().0, names(&["B.cs"]));
}

/// Closing the solution asks about its unsaved files first, and a close that is cancelled changes nothing that is remembered.
#[test]
fn close_when_the_question_is_cancelled_should_change_nothing_that_is_remembered() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first]);
    let shell = opened(&files);
    let unsaved = files.solution_path();
    shell.context.update(|app| {
        register_changed_files(app, ChangedFilesHook { changed_files: Rc::new(move |_| vec![unsaved.clone()]), save: Rc::new(|_, _| None) });
    });
    shell.run("file.close-solution", &[]);
    let question = shell.state("shell.question");
    let id = question.get("id").map_or_default(ToString::to_string);

    // Act
    shell.run(ANSWER_QUESTION.as_str(), &[("question", &id), ("answer", "cancel")]);

    // Assert
    assert_eq!(remembered(&files), names(&["A.cs"]));
    shell.open(&[&second]);
    shell.pass(10);
    assert_eq!(remembered(&files), names(&["B.cs", "A.cs"]), "the solution is still open and remembered");
}

/// Covers RECENTSLN-008 and RECENTSLN-010 with SOLSTATE-020: the documents are remembered before File > Close Solution closes them, those outside the folder of
/// the solution too, and are back, with the same one active, when the solution is opened again.
#[test]
fn close_solution_when_the_command_closes_the_documents_should_remember_them_first() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    let outside = files.write("Outside/C.cs", "");
    let shell = opened(&files);
    shell.open(&[&outside, &first, &second]);
    shell.open(&[&first]);
    let before = shell.tabs();

    // Act
    shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!(shell.tabs(), (Vec::new(), String::new()), "the documents close with their solution");
    assert_eq!(remembered(&files), names(&["B.cs", "A.cs", "C.cs"]));
    shell.open_solution(&files);
    assert_eq!(shell.tabs(), before);
}

/// Covers SOLSTATE-051: automation shows the documents that came back like all others.
#[test]
fn state_when_documents_came_back_should_show_them_like_others() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first, &second]);

    // Act
    let shell = opened(&files);

    // Assert
    let state = shell.state("shell.documents");
    assert_eq!(state.get("active"), Some(&json!(first.to_string_lossy())));
    let paths = state.get("documents").and_then(Value::as_array).into_iter().flatten().filter_map(|document| document.get("path").cloned());
    assert_eq!(paths.collect::<Vec<_>>(), [json!(first.to_string_lossy()), json!(second.to_string_lossy())]);
}

/// Covers SOLSTATE-027: a Rustide that never starts the service, as one without a window, neither opens documents again nor changes what is remembered.
#[test]
fn open_when_the_service_was_never_started_should_leave_everything() {
    // Arrange
    let (files, [first, second]) = shop(["A.cs", "B.cs"]);
    remember(&files, &[&first]);
    let shell = ReopeningShell::without_a_window(&files);

    // Act
    shell.open_solution(&files);
    shell.open(&[&second]);
    shell.close_solution();

    // Assert
    assert_eq!(shell.tabs().0, names(&["B.cs"]));
    assert_eq!(remembered(&files), names(&["A.cs"]));
}
