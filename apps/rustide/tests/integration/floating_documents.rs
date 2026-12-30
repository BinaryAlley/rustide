//! Integration tests for floating documents of the [`rustide::Workbench`] with the real editor (specs/shell/document-well.md): typing in the window of one, and
//! that no unsaved text is lost there (DOCWELL-067, DOCWELL-072, DOCWELL-073).

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::saving_shell::{FIRST, OPENED, SECOND, SavingShell, THEIRS, TYPED, Way};

/// Lets the document `name` float, which was typed into, and returns its window, which has the keys.
///
/// # Errors
///
/// Returns that no window opened.
fn float_typed(shell: &SavingShell, name: &str) -> Result<VisualTestContext, String> {
    shell.open_and_type(name);
    let before = shell.context.windows();
    let outcome = shell.run("window.float-document", &[]);
    if outcome != CommandOutcome::Completed {
        return Err(format!("{name} does not float: {outcome:?}"));
    }
    let handle = shell.context.windows().into_iter().find(|handle| !before.contains(handle)).ok_or("the document has no window")?;
    let mut window = VisualTestContext::from_window(handle, &shell.context);
    window.update(|opened, _| opened.activate_window());
    window.run_until_parked();
    Ok(window)
}

/// Returns whether the document `name` floats.
fn is_floating(shell: &SavingShell, name: &str) -> bool {
    shell.document(name).get("floating").is_some_and(|place| !place.is_null())
}

/// Returns the text of the document `name` now.
fn text(shell: &SavingShell, name: &str) -> String {
    shell.seen(name).text.unwrap_or_default()
}

/// Covers DOCWELL-067 and DOCWELL-072: what is typed in the window goes into the document, Undo there takes back also what was typed before it floated, and
/// Ctrl+S writes the file.
#[test]
fn press_when_the_window_of_a_document_has_the_keys_should_type_undo_and_save_there() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    shell.open_file(SECOND);
    let mut window = float_typed(&shell, FIRST).expect("the document floats");

    // Act
    window.simulate_input("x");
    window.run_until_parked();
    let typed = text(&shell, FIRST);
    window.simulate_keystrokes("ctrl-s");
    shell.settle();
    let saved = shell.seen(FIRST);
    window.simulate_keystrokes("ctrl-z ctrl-z ctrl-z");
    shell.settle();

    // Assert
    assert_eq!(typed, format!("{TYPED}x{OPENED}"));
    assert_eq!((saved.is_unsaved, saved.on_disk), (Some(false), Some(typed.into_bytes())));
    assert_eq!((text(&shell, FIRST), text(&shell, SECOND)), (OPENED.to_owned(), OPENED.to_owned()), "the steps from before it floated are there");
}

/// Covers DOCWELL-073: when saving is refused as the document closes, it floats on with its text.
#[test]
fn close_document_when_saving_a_floating_one_fails_should_keep_its_text_and_window() {
    // Arrange
    let shell = SavingShell::new(Way::CloseDocument).expect("the workbench opens");
    let _window = float_typed(&shell, FIRST).expect("the document floats");
    let window_count = shell.context.windows().len();
    shell.replace_by_a_folder(FIRST);

    // Act
    shell.run("window.close-document", &[]);
    shell.answer("save");
    if shell.question().is_some() {
        shell.answer("cancel");
    }

    // Assert
    assert_eq!(text(&shell, FIRST), format!("{TYPED}{OPENED}"));
    assert_eq!((is_floating(&shell, FIRST), shell.document(FIRST).get("isDirty").cloned()), (true, Some(json!(true))));
    assert_eq!(shell.context.windows().len(), window_count, "its window stays");
}

/// Covers DOCWELL-073 with OUTSIDE-020: when the file of a floating document with changes is changed by another program, Rustide asks, and Keep loses nothing.
#[test]
fn follow_changed_files_when_a_floating_document_has_changes_should_ask_and_keep_them() {
    // Arrange
    let shell = SavingShell::new(Way::Save).expect("the workbench opens");
    let _window = float_typed(&shell, FIRST).expect("the document floats");
    shell.write(FIRST, THEIRS);

    // Act
    let question = shell.follow(&[FIRST]);
    let while_asked = text(&shell, FIRST);
    shell.answer("keep");

    // Assert
    assert!(question.is_some(), "Rustide asks which version to keep");
    assert_eq!((while_asked, text(&shell, FIRST)), (format!("{TYPED}{OPENED}"), format!("{TYPED}{OPENED}")));
    assert_eq!((is_floating(&shell, FIRST), shell.seen(FIRST).on_disk), (true, Some(THEIRS.as_bytes().to_vec())));
}

/// Covers DOCWELL-073: exiting asks about a floating document, and Cancel leaves everything as it is.
#[test]
fn exit_when_a_floating_document_has_changes_should_ask_and_stay_after_cancel() {
    // Arrange
    let shell = SavingShell::new(Way::Exit).expect("the workbench opens");
    let _window = float_typed(&shell, FIRST).expect("the document floats");
    let window_count = shell.context.windows().len();

    // Act
    shell.run("file.exit", &[]);
    let asked = shell.state("shell.question").pointer("/items/0/path").and_then(Value::as_str).map(str::to_owned);
    shell.answer("cancel");

    // Assert
    assert_eq!(asked, Some(shell.path(FIRST).to_string_lossy().into_owned()));
    assert_eq!((text(&shell, FIRST), is_floating(&shell, FIRST)), (format!("{TYPED}{OPENED}"), true));
    assert_eq!(shell.context.windows().len(), window_count);
}

/// Covers DOCWELL-073: when the user says Save as Rustide exits, the text that was typed in the floating window is in the file, and Rustide goes.
#[test]
fn exit_when_a_floating_document_is_to_be_saved_should_write_its_text_and_go() {
    // Arrange
    let shell = SavingShell::new(Way::Exit).expect("the workbench opens");
    let _window = float_typed(&shell, FIRST).expect("the document floats");

    // Act
    shell.run("file.exit", &[]);
    shell.answer("save");
    shell.settle();

    // Assert
    assert_eq!(shell.seen(FIRST).on_disk, Some(format!("{TYPED}{OPENED}").into_bytes()));
    assert!(shell.goes_on(Way::Exit), "Rustide does not exit");
}
