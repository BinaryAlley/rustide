//! Integration tests for going to the places of messages and entries: while a document loads, and after it was closed (ERRORLIST-033, OUTPUT-052), and for
//! going to the name of a symbol (GODEF-002).

use std::{
    cell::RefCell,
    env, fs,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::{
    DocumentEditorFactory, DocumentEntry, DocumentFocus, DocumentView as _, ErrorListService, OutputService, go_to_name, go_to_place, open_at_name,
    open_at_place, register_document_editor,
};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::json;

use crate::{
    chosen_settings::choose,
    file_command_shell::FileCommandShell,
    loading_document_view::{LoadStage, LoadingDocumentView},
    selecting_document_view::SelectingDocumentView,
};

/// Covers ERRORLIST-033 and OUTPUT-052: without saving, the edits are gone, and the places are where they were reported; after saving they stay.
#[test]
fn open_entry_when_its_document_was_closed_should_go_where_the_code_is_in_the_file() {
    for (answer, expected_line) in [("dont-save", 2_usize), ("save", 5)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        let path = folder.path().join("Customer.txt");
        fs::write(&path, "one\ntwo\n").expect("the file can be written");
        let output = shell.context.update(|app| OutputService::register(app, "Build")).expect("the name is new");
        let source = shell.context.update(|app| ErrorListService::source(app, "Build")).expect("the name is new");
        let place = FilePlace { path: path.clone(), line: 2, column: None };
        let message = OutputMessage { severity: Severity::Error, place: Some(place) };
        output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: Some(message) }]);
        source.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: "broken".to_owned(),
            project: None,
            place: Some(EntryPlace { path: path.clone(), start: Some(SourcePosition { line: 2, column: None }), end: None }),
            tool: None,
            help_address: None,
            explanation: None,
        });
        source.publish();
        shell.settle();
        shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        shell.change(&path);
        shell.insert_lines(&path, 0, 3);
        let while_open = shell.state("error-list.entries")["entries"][0].clone();

        // Act
        shell.run("window.close-document", &[]);
        let question = shell.state("shell.question")["id"].to_string();
        shell.run("window.answer-question", &[("question", &question), ("answer", answer)]);
        shell.settle();

        // Assert
        assert_eq!(while_open["line"], json!(5), "answer: {answer}");
        assert!(shell.tabs().0.is_empty(), "the document is still open, answer: {answer}");
        assert_eq!(shell.state("error-list.entries")["entries"][0]["line"], json!(expected_line), "answer: {answer}");
        for (command, argument, value) in [("output.go-to-message", "line", "0".to_owned()), ("error-list.open-entry", "entry", while_open["id"].to_string())] {
            shell.run(command, &[(argument, &value)]);
            assert_eq!(shell.caret(&path), Some((expected_line - 1, 0)), "command: {command}, answer: {answer}");
            shell.run("window.close-document", &[]);
        }
    }
}

/// The views that the editor for `.slow` files created, oldest first.
type CreatedViews = Rc<RefCell<Vec<Entity<LoadingDocumentView>>>>;

/// Returns the shell with an editor for `.slow` files whose documents load when the test says so, after going to a message in line 7 of the file at `path`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_going_to(path: &Path) -> Result<(FileCommandShell, CreatedViews), String> {
    let shell = FileCommandShell::new()?;
    let created = CreatedViews::default();
    let factory_created = Rc::clone(&created);
    let open = Rc::new(move |opened_path, open_app: &mut App| {
        let view = open_app.new(|view_context| LoadingDocumentView::new(opened_path, view_context));
        factory_created.borrow_mut().push(view.clone());
        DocumentEntry::new(&view, open_app)
    });
    let output = shell.context.update(|app| {
        register_document_editor(app, DocumentEditorFactory { id: "loading", can_open: |name| name.extension().is_some_and(|end| end == "slow"), open });
        OutputService::register(app, "Build")
    })?;
    let place = FilePlace { path: path.to_path_buf(), line: 7, column: None };
    let message = OutputMessage { severity: Severity::Error, place: Some(place) };
    output.append([OutputEntry { text: "broken".to_owned(), project_number: None, message: Some(message) }]);
    shell.settle();
    shell.run("output.go-to-message", &[("line", "0")]);
    Ok((shell, created))
}

/// Makes `stage` how far the document of `view` is.
fn set_stage(shell: &FileCommandShell, view: &Entity<LoadingDocumentView>, stage: LoadStage) {
    shell.context.update(|app| view.update(app, |document, context| document.set_stage(stage, context)));
    shell.settle();
}

/// Returns the line of the caret of the document of `view`, counted from 0, or `None` while it has none.
fn caret_line(shell: &FileCommandShell, view: &Entity<LoadingDocumentView>) -> Option<usize> {
    shell.context.read(|app| view.read(app).caret_position()).map(|position| position.line.get())
}

/// Covers OUTPUT-050 and OUTPUT-052: the caret waits for the document to load, and only for that. Once loading failed the place is given up, so that the
/// document stays where it is when it is loaded after all.
#[test]
fn go_to_message_when_the_document_is_loading_should_move_the_caret_only_when_it_loads_at_once() {
    use LoadStage::{Failed, Loading, Ready};

    for (stages, expected_line) in [(vec![Loading, Ready], 6), (vec![Failed, Ready], 0), (vec![Failed, Loading, Ready], 0)] {
        // Arrange
        let path = env::temp_dir().join("Customer.slow");
        let (shell, created) = shell_going_to(&path).expect("the shell can be set up");
        let view = created.borrow().last().cloned().expect("the document was opened");

        // Act
        for stage in &stages {
            set_stage(&shell, &view, *stage);
        }

        // Assert
        assert_eq!(caret_line(&shell, &view), Some(expected_line), "stages: {stages:?}");
    }
}

/// Covers OUTPUT-050 and BUILDBASE-005: the place belongs to the document that was opened for it. When that one is closed before it has loaded, the end of
/// its loading moves no caret and changes no place of the history, also when the file was opened again meanwhile.
#[test]
fn go_to_message_when_the_document_is_closed_while_it_loads_should_give_the_place_up() {
    for is_opened_again in [false, true] {
        // Arrange
        let path = env::temp_dir().join("Customer.slow");
        let (shell, created) = shell_going_to(&path).expect("the shell can be set up");
        let closed = created.borrow().last().cloned().expect("the document was opened");
        shell.run("window.close-document", &[]);
        if is_opened_again {
            shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
            let opened_again = created.borrow().last().cloned().expect("the document was opened again");
            set_stage(&shell, &opened_again, LoadStage::Ready);
        }
        let history = shell.state("shell.navigation-history");

        // Act
        set_stage(&shell, &closed, LoadStage::Ready);

        // Assert
        assert_eq!(created.borrow().len(), if is_opened_again { 2 } else { 1 });
        for view in created.borrow().iter() {
            assert_eq!(caret_line(&shell, view), Some(0), "opened again: {is_opened_again}");
        }
        assert_eq!(shell.state("shell.navigation-history"), history, "opened again: {is_opened_again}");
    }
}

/// Nothing keeps a document that was closed while it loads, so its reading can be dropped.
#[test]
fn go_to_message_when_the_document_is_closed_while_it_loads_should_let_go_of_it() {
    // Arrange
    let (shell, created) = shell_going_to(&env::temp_dir().join("Customer.slow")).expect("the shell can be set up");
    let view = created.borrow_mut().pop().map(|view| view.downgrade()).expect("the document was opened");
    let is_kept_while_open = view.upgrade().is_some();

    // Act
    shell.run("window.close-document", &[]);
    shell.settle();

    // Assert
    assert!(is_kept_while_open);
    assert!(view.upgrade().is_none(), "something still holds the closed document");
}

/// Covers FINDFILES-034: a list in which the user goes from one place to the next keeps the focus, whether the document opens or is open already, until the
/// place is asked for with it.
#[test]
fn go_to_place_when_the_focus_stays_should_show_the_place_and_leave_the_focus_where_it_is() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let [first, second] = ["first.txt", "second.txt"].map(|name| env::temp_dir().join(name));
    let focus_handle = shell.explorer_focus();
    window.update(|drawn, app| {
        drawn.activate_window();
        drawn.focus(&focus_handle, app);
    });
    let mut go_to = |path: &Path, focus| {
        let start = SourcePosition { line: 1, column: None };
        let outcome = window.update(|_, app| go_to_place(&shell.documents, path, Some(start..start), focus, app));
        window.run_until_parked();
        let has_kept_focus = window.update(|drawn, _| focus_handle.is_focused(drawn));
        (outcome, shell.tabs().1, has_kept_focus)
    };

    // Act
    let steps = [(&first, DocumentFocus::Stays), (&second, DocumentFocus::Stays), (&first, DocumentFocus::Stays), (&first, DocumentFocus::Moves)];
    let reached = steps.map(|(path, focus)| go_to(path, focus));

    // Assert
    let expected = [(&first, true), (&second, true), (&first, true), (&first, false)];
    assert_eq!(reached, expected.map(|(path, has_kept_focus)| (Ok(()), Some(path.clone()), has_kept_focus)));
}

/// Covers DOCWELL-052 and DOCWELL-053: a file that is shown from a list is a preview while the focus stays there and the settings let it; asking for it with
/// the focus keeps it.
#[test]
fn go_to_place_when_the_focus_stays_should_open_a_preview_as_the_settings_say() {
    let (all, lists) = ("document-well.open-new-files-as-preview", "document-well.preview-files-in-find-results");
    let cases = [
        ("by default", None, DocumentFocus::Stays, true),
        ("no previews", Some(all), DocumentFocus::Stays, false),
        ("no previews from lists", Some(lists), DocumentFocus::Stays, false),
        ("with the focus", None, DocumentFocus::Moves, false),
    ];
    for (case, switched_off, focus, expected) in cases {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        if let Some(name) = switched_off {
            choose(&shell.context, name, json!(false));
        }
        let path = env::temp_dir().join("shown.txt");
        let go_to = |wanted| shell.context.update(|app| go_to_place(&shell.documents, &path, None, wanted, app));
        let is_preview = || shell.context.read(|app| shell.documents.read(app).is_preview(&path));

        // Act
        let shown = go_to(focus);
        let is_preview_at_first = is_preview();
        let opened = go_to(DocumentFocus::Moves);

        // Assert
        assert_eq!((shown, opened), (Ok(()), Ok(())), "{case}");
        assert_eq!((is_preview_at_first, is_preview()), (expected, false), "{case}");
    }
}

/// Covers DOCWELL-052: going to a symbol opens a file as a preview, and leaves one that is open the tab it has.
#[test]
fn open_at_name_when_the_file_is_not_open_should_open_a_preview() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let [kept, new] = ["kept.txt", "new.txt"].map(|name| env::temp_dir().join(name));
    let name = SourcePosition { line: 1, column: None };
    let go_to = |path: &Path| shell.context.update(|app| open_at_name(&shell.documents, path, name..name, app));
    let is_preview = |path: &Path| shell.context.read(|app| shell.documents.read(app).is_preview(path));
    shell.context.update(|app| open_at_place(&shell.documents, &kept, None, app)).expect("the fake editor opens every file");

    // Act
    let outcomes = [go_to(&kept), go_to(&new), go_to(&new)];

    // Assert
    assert_eq!(outcomes, [Ok(()), Ok(()), Ok(())]);
    assert_eq!((is_preview(&kept), is_preview(&new)), (false, true));
}

/// The views that the editor for `.named` files created, oldest first.
type SelectingViews = Rc<RefCell<Vec<Entity<SelectingDocumentView>>>>;

/// The selection of a document and the place of its caret, each `None` while the document has no caret.
type Reached = (Option<Range<TextPosition>>, Option<TextPosition>);

/// Returns the shell with an editor for `.named` files, whose documents hold a comment over the line `class Shelf { }` and keep both ends of what is
/// selected in them. If `is_loading` says so, a document is still being read until the test ends that.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_that_selects(is_loading: bool) -> Result<(FileCommandShell, SelectingViews), String> {
    let shell = FileCommandShell::new()?;
    let created = SelectingViews::default();
    let factory_created = Rc::clone(&created);
    let open = Rc::new(move |opened_path, open_app: &mut App| {
        let view = open_app.new(|view_context| SelectingDocumentView::new(opened_path, &["// a shelf", "class Shelf { }"], is_loading, view_context));
        factory_created.borrow_mut().push(view.clone());
        DocumentEntry::new(&view, open_app)
    });
    shell.context.update(|app| {
        register_document_editor(app, DocumentEditorFactory { id: "selecting", can_open: |name| name.extension().is_some_and(|end| end == "named"), open });
    });
    Ok((shell, created))
}

/// Returns where the name `Shelf` stands in a document of [`shell_that_selects`], as a language service names it and as positions in the text.
fn shelf_name() -> (Range<SourcePosition>, Range<TextPosition>) {
    let in_text = |column| TextPosition::new(LineIndex::new(1), ByteOffset::new(column));
    (SourcePosition { line: 2, column: Some(7) }..SourcePosition { line: 2, column: Some(12) }, in_text(6)..in_text(11))
}

/// Returns what is selected in the document at `path` and where its caret is, or `None` when no such document is open.
fn reached_in(shell: &FileCommandShell, path: &Path) -> Option<Reached> {
    shell.context.read(|app| shell.documents.read(app).find(path).map(|entry| (entry.selected_range(app), entry.caret_position(app))))
}

/// Covers GODEF-002: going to a name opens its file and puts the caret before the name with nothing selected, where going to a place selects it.
#[test]
fn open_at_name_when_the_document_opens_should_put_the_caret_before_the_name_and_select_nothing() {
    // Arrange
    let (shell, _) = shell_that_selects(false).expect("the shell can be set up");
    let path = env::temp_dir().join("Shelf.named");
    let (name, selected) = shelf_name();

    // Act
    let to_name = shell.context.update(|app| open_at_name(&shell.documents, &path, name.clone(), app));
    let at_name = reached_in(&shell, &path);
    let to_place = shell.context.update(|app| open_at_place(&shell.documents, &path, Some(name), app));
    let at_place = reached_in(&shell, &path);

    // Assert
    assert_eq!((to_name, to_place), (Ok(()), Ok(())));
    assert_eq!(shell.tabs(), (vec![path.clone()], Some(path)), "the file is open once, and in front");
    assert_eq!(at_name, Some((Some(selected.start..selected.start), Some(selected.start))));
    assert_eq!(at_place, Some((Some(selected.clone()), Some(selected.end))), "a place that is no name keeps the caret at its end");
}

/// Covers FINDREF-013: going to a name with the focus staying where it is brings its file to the front with the caret before the name, as opening it does.
#[test]
fn go_to_name_when_the_focus_stays_should_put_the_caret_before_the_name() {
    // Arrange
    let (shell, _) = shell_that_selects(false).expect("the shell can be set up");
    let path = env::temp_dir().join("Shelf.named");
    let (name, selected) = shelf_name();

    // Act
    let outcome = shell.context.update(|app| go_to_name(&shell.documents, &path, name.start, DocumentFocus::Stays, app));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(shell.tabs(), (vec![path.clone()], Some(path.clone())));
    assert_eq!(reached_in(&shell, &path), Some((Some(selected.start..selected.start), Some(selected.start))));
}

/// Covers GODEF-002: a name without a length is a place for the caret, and nothing is selected there.
#[test]
fn open_at_name_when_the_name_is_empty_should_put_the_caret_there() {
    // Arrange
    let (shell, _) = shell_that_selects(false).expect("the shell can be set up");
    let path = env::temp_dir().join("Shelf.named");
    let (name, selected) = shelf_name();

    // Act
    let outcome = shell.context.update(|app| open_at_name(&shell.documents, &path, name.start..name.start, app));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(reached_in(&shell, &path), Some((Some(selected.start..selected.start), Some(selected.start))));
}

/// Covers GODEF-002 and OUTPUT-050: while the file of the name is still being read there is no caret, and once it has been read the caret stands before the
/// name with nothing selected.
#[test]
fn open_at_name_when_the_document_is_loading_should_put_the_caret_before_the_name_once_it_has_loaded() {
    // Arrange
    let (shell, created) = shell_that_selects(true).expect("the shell can be set up");
    let path = env::temp_dir().join("Shelf.named");
    let (name, selected) = shelf_name();
    let outcome = shell.context.update(|app| open_at_name(&shell.documents, &path, name, app));
    let while_loading = reached_in(&shell, &path);
    let view = created.borrow().last().cloned().expect("the document was opened");

    // Act
    shell.context.update(|app| view.update(app, SelectingDocumentView::finish_loading));
    shell.settle();

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(while_loading, Some((None, None)));
    assert_eq!(reached_in(&shell, &path), Some((Some(selected.start..selected.start), Some(selected.start))));
}

/// Covers GODEF-002: a name in a file that no editor opens, or whose path is not absolute, opens nothing, and the caller is told why.
#[test]
fn open_at_name_when_the_file_cannot_be_opened_should_say_why_and_open_nothing() {
    for (case, path) in [("no editor opens it", env::temp_dir().join("Shelf.unknown")), ("the path is not absolute", PathBuf::from("Shelf.named"))] {
        // Arrange
        let (shell, created) = shell_that_selects(false).expect("the shell can be set up");
        let (name, _) = shelf_name();

        // Act
        let outcome = shell.context.update(|app| open_at_name(&shell.documents, &path, name, app));
        shell.settle();

        // Assert
        assert!(outcome.as_ref().is_err_and(|why| !why.is_empty()), "case: {case}: {outcome:?}");
        assert_eq!((shell.tabs(), created.borrow().len()), ((Vec::new(), None), 0), "case: {case}");
    }
}
