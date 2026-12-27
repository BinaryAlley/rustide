//! Integration tests for [`ReturningTab`] (specs/shell/solution-folder-state.md, SOLSTATE-035).

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp};
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, REOPEN_DOCUMENTS, ReturningTab, keep_waiting_tab_as, main_document_well, register_returning_tabs,
};
use rustide_workspace::{RememberedTabs, TabWords, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{
    remembering_document_view::RememberingDocumentView,
    reopening_shell::{ReopeningShell, place_at, remembered},
};

/// What the feature of these tests did, and what it waits for.
#[derive(Debug, Default)]
struct Notes {
    /// The names of the tabs that it began to open, with who that was done for.
    begun: Vec<(String, CommandOrigin)>,
    /// Lets the tab that is being opened go on, or tells why it cannot be opened. Nothing waits while there is none.
    answers: Vec<oneshot::Sender<Result<(), String>>>,
    /// Whether opening waits for an answer.
    waits: bool,
}

/// Opens the tab `name` of the feature in the well, as it does for a user who asks for it.
#[expect(clippy::expect_used, reason = "the shell of these tests has a well, or the test fails")]
fn open_note(name: &str, app: &mut App) {
    let view = app.new(|context| {
        let mut view = RememberingDocumentView::without_file(&format!("note:{name}"), context);
        view.words = Some(TabWords::new("note").with_name("name", name));
        view
    });
    let entry = DocumentEntry::new(&view, app);
    let well = main_document_well(app).expect("the shell has a well");
    well.update(app, |documents, context| documents.open(entry, context));
}

/// Lets `shell` bring back the tabs of the feature, which notes in `notes` what it does.
fn register(shell: &ReopeningShell, notes: &Rc<RefCell<Notes>>) {
    let known = Rc::clone(notes);
    let restore = Rc::new(move |words: &TabWords, _: &mut App| {
        let name = words.name("name")?.to_owned();
        let log = Rc::clone(&known);
        let opened = name.clone();
        let open = Rc::new(move |open_app: &mut App| {
            log.borrow_mut().begun.push((opened.clone(), CommandDispatcher::origin(open_app)));
            let waits = log.borrow().waits;
            let waiting = waits.then(oneshot::channel).map(|(answer, answered)| {
                log.borrow_mut().answers.push(answer);
                answered
            });
            let shown = opened.clone();
            open_app.spawn(async move |task_context: &mut AsyncApp| {
                if let Some(answered) = waiting {
                    answered.await.map_err(|_| "nobody answered".to_owned())??;
                }
                task_context.update(|app| open_note(&shown, app));
                Ok(())
            })
        });
        let identifier = PathBuf::from(format!("note:{name}"));
        Some(ReturningTab { identifier, title: name.into(), guarded_title: None, tooltip: "A note".into(), icon_name: "compare", open })
    });
    shell.context.update(|app| register_returning_tabs(app, "note", restore));
}

/// Starts a Rustide for `files` whose feature notes in `notes` what it does.
fn started(files: &SolutionOnDisk, notes: &Rc<RefCell<Notes>>) -> ReopeningShell {
    let shell = ReopeningShell::new(files);
    register(&shell, notes);
    shell
}

/// Returns a solution with which the tabs `names` were open, in this order, the last one active. A name with a dot is a file.
#[expect(clippy::expect_used, reason = "the last tab was opened just before, or the test fails")]
fn solution_with(names: &[&str]) -> SolutionOnDisk {
    let files = SolutionOnDisk::new();
    let shell = started(&files, &Rc::default());
    shell.open_solution(&files);
    for name in names.iter().rev() {
        if name.contains('.') { shell.open(&[&files.write(&format!("Shop/{name}"), "text\n")]) } else { shell.context.update(|app| open_note(name, app)) }
    }
    if let Some(last) = names.last() {
        let path = if last.contains('.') { files.path(&format!("Shop/{last}")) } else { PathBuf::from(format!("note:{last}")) };
        shell.change_well(|well, context| well.activate(&path, context).expect("the tab is open"));
    }
    shell.close_solution();
    files
}

/// Returns the names in `notes` of the tabs that were begun to be opened.
fn begun(notes: &Rc<RefCell<Notes>>) -> Vec<String> {
    notes.borrow().begun.iter().map(|(name, _)| name.clone()).collect()
}

/// Returns the names `names` as owned ones.
fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Returns the state of the tab `name` in `shell`, as the list of documents tells it.
fn state_of(shell: &ReopeningShell, name: &str) -> Value {
    shell.context.read(|app| shell.documents.read(app).find(Path::new(&format!("note:{name}"))).map(|entry| entry.state(app))).unwrap_or_default()
}

#[test]
fn open_when_tabs_that_are_no_files_were_open_should_bring_them_back_in_order_and_open_only_the_active_one() {
    // Arrange
    let files = solution_with(&["first", "a.txt", "second", "third", "b.txt", "active"]);
    let notes: Rc<RefCell<Notes>> = Rc::default();
    let shell = started(&files, &notes);

    // Act
    shell.open_solution(&files);

    // Assert
    assert_eq!(shell.tabs(), (names(&["first", "a.txt", "second", "third", "b.txt", "note:active"]), "note:active".to_owned()));
    assert_eq!(notes.borrow().begun, [("active".to_owned(), CommandOrigin::User)]);
}

#[test]
fn activate_when_a_tab_was_not_opened_yet_should_open_it_in_its_place() {
    // Arrange
    let files = solution_with(&["first", "second", "b.txt"]);
    let notes: Rc<RefCell<Notes>> = Rc::default();
    let shell = started(&files, &notes);
    shell.open_solution(&files);
    let before = begun(&notes);

    // Act
    let outcome = shell.run("window.activate-document", &[("path", "note:second")]);

    // Assert
    assert_eq!((outcome, before), (CommandOutcome::Completed, Vec::new()));
    assert_eq!(shell.tabs(), (names(&["first", "note:second", "b.txt"]), "note:second".to_owned()));
    assert_eq!(begun(&notes), names(&["second"]));
}

#[test]
fn open_when_the_tab_was_pinned_and_had_a_place_should_keep_both() {
    // Arrange
    let files = solution_with(&["other", "note"]);
    let first = started(&files, &Rc::default());
    first.open_solution(&files);
    first.change_view(Path::new("note:note"), |view| view.place = Some(place_at(7)));
    first.change_well(|well, context| well.toggle_pinned(Path::new("note:note"), context).expect("the tab is open"));
    first.close_solution();
    let second = started(&files, &Rc::default());

    // Act
    second.open_solution(&files);

    // Assert
    assert_eq!(second.tabs(), (names(&["*note:note", "other"]), "*note:note".trim_start_matches('*').to_owned()));
    assert_eq!(second.place(Path::new("note:note")), Some(place_at(7)));
}

#[test]
fn open_when_the_user_goes_to_another_tab_meanwhile_should_leave_that_one_active() {
    // Arrange
    let files = solution_with(&["a.txt", "slow"]);
    let notes = Rc::new(RefCell::new(Notes { waits: true, ..Notes::default() }));
    let shell = started(&files, &notes);
    shell.open_solution(&files);
    let while_waiting = state_of(&shell, "slow").get("isLoading").cloned();
    shell.run("window.activate-document", &[("path", &files.path("Shop/a.txt").to_string_lossy())]);

    // Act
    let answer = notes.borrow_mut().answers.pop().expect("the tab is being opened");
    answer.send(Ok(())).expect("the tab waits for this");
    shell.settle();

    // Assert
    assert_eq!(while_waiting, Some(json!(true)));
    assert_eq!(shell.tabs(), (names(&["a.txt", "note:slow"]), "a.txt".to_owned()));
}

#[test]
fn close_when_a_tab_is_being_opened_should_give_that_up() {
    // Arrange
    let files = solution_with(&["a.txt", "slow"]);
    let notes = Rc::new(RefCell::new(Notes { waits: true, ..Notes::default() }));
    let shell = started(&files, &notes);
    shell.open_solution(&files);

    // Act
    shell.change_well(|well, context| well.close(Path::new("note:slow"), context).expect("the tab is open"));

    // Assert
    let answer = notes.borrow_mut().answers.pop().expect("the tab was being opened");
    assert!(answer.is_canceled(), "nothing waits for the answer any more");
    assert_eq!(shell.tabs(), (names(&["a.txt"]), "a.txt".to_owned()));
}

#[test]
fn open_when_the_user_asks_for_a_tab_that_waits_should_show_it_in_its_place() {
    // Arrange
    let files = solution_with(&["first", "a.txt"]);
    let shell = started(&files, &Rc::default());
    shell.open_solution(&files);

    // Act
    shell.context.update(|app| open_note("first", app));
    shell.settle();

    // Assert
    assert_eq!(shell.tabs(), (names(&["note:first", "a.txt"]), "note:first".to_owned()));
}

#[test]
fn open_when_the_feature_says_why_not_should_show_that_and_try_again_when_shown_again() {
    // Arrange
    let files = solution_with(&["a.txt", "gone"]);
    let notes = Rc::new(RefCell::new(Notes { waits: true, ..Notes::default() }));
    let shell = started(&files, &notes);
    shell.open_solution(&files);

    // Act
    let answer = notes.borrow_mut().answers.pop().expect("the tab is being opened");
    answer.send(Err("The note of Anna is gone.".to_owned())).expect("the tab waits for this");
    shell.settle();

    // Assert
    let state = state_of(&shell, "gone");
    assert_eq!([state.get("problem"), state.get("isLoading")], [Some(&json!("The note of Anna is gone.")), Some(&json!(false))]);
    let for_agent = shell.context.update(|app| {
        let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));
        CommandDispatcher::run_for(app, agent, |agent_app| {
            shell.documents.read(agent_app).find(Path::new("note:gone")).map(|entry| entry.state(agent_app).to_string())
        })
    });
    assert!(for_agent.as_ref().is_some_and(|told| !told.contains("Anna")), "an agent reads no names: {for_agent:?}");
    notes.borrow_mut().waits = false;
    shell.run("window.activate-document", &[("path", &files.path("Shop/a.txt").to_string_lossy())]);
    shell.run("window.activate-document", &[("path", "note:gone")]);
    assert_eq!(shell.tabs(), (names(&["a.txt", "note:gone"]), "note:gone".to_owned()));
}

#[test]
fn open_when_nothing_makes_a_tab_of_the_words_should_leave_it_out_without_a_word() {
    // Arrange
    let files = solution_with(&["first", "a.txt", "last"]);
    let shell = ReopeningShell::new(&files);

    // Act
    shell.open_solution(&files);

    // Assert
    assert_eq!(shell.tabs(), (names(&["a.txt"]), "a.txt".to_owned()));
    assert!(!shell.status().contains("no longer"), "status: {}", shell.status());
}

#[test]
fn open_when_the_same_words_are_remembered_twice_should_bring_back_one_tab() {
    // Arrange
    let files = solution_with(&["first", "a.txt"]);
    let mut remembered_tabs = RememberedTabs::read(&files.state_folder()).unwrap_or_default();
    remembered_tabs.tabs.extend(remembered_tabs.tabs.clone());
    remembered_tabs.write(&files.state_folder()).expect("the folder is writable");
    let shell = started(&files, &Rc::default());

    // Act
    shell.open_solution(&files);

    // Assert
    assert_eq!(remembered_tabs.tabs.len(), 2);
    assert_eq!(shell.tabs(), (names(&["first", "a.txt"]), "a.txt".to_owned()));
}

#[test]
fn close_when_tabs_were_not_opened_should_close_and_remember_them() {
    // Arrange
    let files = solution_with(&["first", "a.txt", "second"]);
    let shell = started(&files, &Rc::default());
    shell.open_solution(&files);

    // Act
    let outcome = shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!((outcome, shell.tabs().0), (CommandOutcome::Completed, names(&["note:second"])));
    let kept = RememberedTabs::read(&files.state_folder()).unwrap_or_default().tabs;
    let told: Vec<_> = kept.iter().map(|tab| (tab.words.name("name"), tab.index)).collect();
    assert_eq!(told, [(Some("first"), 0), (Some("second"), 2)]);
    assert_eq!(remembered(&files), names(&["a.txt"]));
}

#[test]
fn open_when_an_agent_opens_the_solution_should_bring_back_none_and_keep_them_remembered() {
    // Arrange
    let files = solution_with(&["first", "second"]);
    let notes: Rc<RefCell<Notes>> = Rc::default();
    let shell = started(&files, &notes);

    // Act
    shell.open_solution_as_agent(&files);
    shell.close_solution();

    // Assert
    assert_eq!((shell.tabs().0, begun(&notes)), (Vec::new(), Vec::new()));
    assert_eq!(RememberedTabs::read(&files.state_folder()).unwrap_or_default().tabs.len(), 2);
}

#[test]
fn open_when_documents_are_not_to_come_back_should_bring_back_no_tabs() {
    // Arrange
    let files = solution_with(&["first", "second"]);
    let shell = started(&files, &Rc::default());
    shell.set(&REOPEN_DOCUMENTS, false);

    // Act
    shell.open_solution(&files);

    // Assert
    assert_eq!(shell.tabs().0, Vec::<String>::new());
}

#[test]
fn keep_waiting_tab_as_when_the_feature_finds_another_identifier_should_let_it_open_in_the_place_of_the_tab() {
    // Arrange
    let files = solution_with(&["first", "second", "b.txt"]);
    let shell = started(&files, &Rc::default());
    shell.open_solution(&files);

    // Act
    shell.context.update(|app| {
        keep_waiting_tab_as(Path::new("note:second"), Path::new("note:other"), app);
        open_note("other", app);
    });
    shell.settle();

    // Assert
    assert_eq!(shell.tabs(), (names(&["first", "note:other", "b.txt"]), "note:other".to_owned()));
}

#[test]
fn keep_waiting_tab_as_when_something_is_open_as_that_should_leave_the_tab_as_it_was() {
    // Arrange
    let files = solution_with(&["first", "second", "b.txt"]);
    let shell = started(&files, &Rc::default());
    shell.open_solution(&files);
    let before = shell.tabs();

    // Act
    shell.context.update(|app| keep_waiting_tab_as(Path::new("note:second"), Path::new("note:first"), app));
    shell.settle();

    // Assert
    assert_eq!(shell.tabs(), before);
}
