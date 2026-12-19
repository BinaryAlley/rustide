//! Integration tests for changes of a document's text that are worked out in the background and put in place afterwards (QUICKFIND-024, FINDFILES-052,
//! GITBASE-098, MCPOPTIONS-054 and AGENTS.md rules 24 and 25).

use std::{fs, ops::Range};

use rustide_commands::CommandOrigin;
use rustide_editor::{PreparedChange, StepId};
use rustide_text::{ByteOffset, TextEdit};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, UndoDirection};

use crate::editor_fixture::EditorFixture;

/// A text with a region from the second line on, and with two matches.
const TEXT: &str = "class Shelf\n{\n    Total = 1;\n    Total = 2;\n}\n";

/// The 1-based line of the region's header.
const HEADER_LINE: &str = "1";

/// Where the matches are.
const MATCHES: [Range<usize>; 2] = [18..23, 33..38];

/// Returns the entry of the only open document.
///
/// # Errors
///
/// Returns that no document is open.
fn entry_of(fixture: &EditorFixture) -> Result<DocumentEntry, String> {
    fixture.context.read(|app| fixture.documents.read(app).active().cloned()).ok_or_else(|| "no document is open".to_owned())
}

/// Works out the change of `entry` that puts `new_text` into the place of every match of [`TEXT`], as a background thread does.
///
/// # Errors
///
/// Returns why there is none.
fn prepare(fixture: &EditorFixture, entry: &DocumentEntry, new_text: &str) -> Result<PreparedChange, String> {
    let edits = MATCHES.map(|range| TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), new_text));
    let text = fixture.context.read(|app| entry.text_to_change(app)).ok_or("the document has no text that can be changed")?;
    text.change(edits.to_vec()).map_err(|error| error.to_string())
}

/// Puts `change` into `entry` on behalf of `origin`.
fn put(fixture: &EditorFixture, entry: &DocumentEntry, change: PreparedChange, origin: CommandOrigin) -> Result<Option<StepId>, String> {
    let put = fixture.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| entry.put_change(change, "Replace All".into(), origin_app)));
    fixture.settle();
    put
}

/// Covers QUICKFIND-024 and UNDOREDO-035: the change becomes one step with its name, the caret stays at its text and the region stays collapsed. A caret that
/// was moved meanwhile is no reason not to make it.
#[test]
fn put_change_when_only_the_caret_moved_should_make_one_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", TEXT).expect("the file opens");
    fixture.run("editor.toggle-outlining-at-line", &[("line", HEADER_LINE)]);
    let entry = entry_of(&fixture).expect("the document is open");
    let change = prepare(&fixture, &entry, "Sum").expect("the change fits");
    fixture.run("editor.set-selection", &[("anchor", "6"), ("head", "11")]);

    // Act
    let is_taken = fixture.context.read(|app| entry.takes_change(&change, app));
    let made = put(&fixture, &entry, change, CommandOrigin::User);

    // Assert
    let (names, ids) = fixture.context.read(|app| (entry.step_names(UndoDirection::Undo, 0..9, app), entry.step_ids(UndoDirection::Undo, 0..9, app)));
    assert!(is_taken);
    assert_eq!(made.expect("the change is made"), ids.first().copied());
    assert_eq!((names, ids.len()), (vec!["Replace All".into()], 1));
    assert_eq!((fixture.text(), fixture.selection()), (TEXT.replace("Total", "Sum"), (6, 11)));
    assert_eq!(fixture.state().pointer("/regions/0/isCollapsed"), Some(&true.into()));
    fixture.run("edit.undo", &[]);
    assert_eq!(fixture.text(), TEXT);
}

/// Covers QUICKFIND-024 and AGENTS.md rule 25: a change that was worked out from an older text, or for other regions, is not put in place, and nothing happens.
/// It makes no difference that the text is the same again.
#[test]
fn put_change_when_the_document_has_changed_should_refuse_and_change_nothing() {
    let typing = ("editor.insert-text", &[("text", "x")][..]);
    let collapsing = ("editor.toggle-outlining-at-line", &[("line", HEADER_LINE)][..]);
    for (case, commands) in [("edited", &[typing][..]), ("edited and undone", &[typing, ("edit.undo", &[])]), ("a region collapsed", &[collapsing])] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Shelf.cs", TEXT).expect("the file opens");
        let entry = entry_of(&fixture).expect("the document is open");
        let change = prepare(&fixture, &entry, "Sum").expect("the change fits");
        for (id, arguments) in commands {
            fixture.run(id, arguments);
        }
        let before = fixture.state();

        // Act
        let is_taken = fixture.context.read(|app| entry.takes_change(&change, app));
        let refused = put(&fixture, &entry, change, CommandOrigin::User);

        // Assert
        assert!(!is_taken, "{case}");
        assert!(refused.is_err_and(|reason| !reason.trim().is_empty()), "{case}");
        assert_eq!(fixture.state(), before, "{case}");
    }
}

/// Covers UNDOREDO-016: when the text would stay as it is, there is no step and the document counts as saved.
#[test]
fn put_change_when_the_text_is_that_already_should_make_no_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", TEXT).expect("the file opens");
    let entry = entry_of(&fixture).expect("the document is open");
    let change = prepare(&fixture, &entry, "Total").expect("the change fits");

    // Act
    let made = put(&fixture, &entry, change, CommandOrigin::User);

    // Assert
    assert_eq!(made.expect("nothing is wrong"), None);
    let (steps, is_dirty) = fixture.context.read(|app| (entry.step_count(UndoDirection::Undo, app), entry.is_dirty(app)));
    assert_eq!((steps, is_dirty, fixture.text().as_str()), (0, false, TEXT));
}

/// Covers GITBASE-098 and MCPOPTIONS-054: a document that the user opened from a closed folder is not changed for an agent, who is told why, and is changed for
/// the user, also right after that.
#[test]
fn put_change_when_the_document_is_closed_to_agents_should_change_it_for_the_user_only() {
    // Arrange
    let settings_folder = tempfile::tempdir().expect("a temporary folder can be made");
    let path = settings_folder.path().join("Shelf.cs");
    fs::write(&path, TEXT).expect("the file can be written");
    let fixture = EditorFixture::with_settings_folder(Some(settings_folder.path())).expect("the shell can be set up");
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
    let entry = entry_of(&fixture).expect("the document is open");
    let [for_agent, for_user] = [(); 2].map(|()| prepare(&fixture, &entry, "Sum").expect("the change fits"));
    let reason = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| entry.check_access(agent_app)));

    // Act
    let refused = put(&fixture, &entry, for_agent, CommandOrigin::Agent(None));
    let after_refusal = fixture.text();
    let made = put(&fixture, &entry, for_user, CommandOrigin::User);

    // Assert
    assert!(reason.is_err(), "the document is not closed to agents");
    assert_eq!(refused.map(|_| ()), reason);
    assert_eq!(after_refusal, TEXT);
    assert!(made.expect("the user may change it").is_some());
    assert_eq!(fixture.text(), TEXT.replace("Total", "Sum"));
}

/// Covers AGENTS.md rule 30: ranges that cannot all be replaced are refused before anything is put in place.
#[test]
fn change_when_the_edits_do_not_fit_the_text_should_refuse() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", TEXT).expect("the file opens");
    let entry = entry_of(&fixture).expect("the document is open");
    let [first, second] = MATCHES;
    let cases = [
        ("in the wrong order", vec![second.clone(), first.clone()]),
        ("overlapping", vec![first.clone(), first.start + 1..second.end]),
        ("behind the end", vec![first, TEXT.len()..TEXT.len() + 1]),
    ];

    for (case, ranges) in cases {
        // Act
        let edits = ranges.into_iter().map(|range| TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), "Sum")).collect();
        let text = fixture.context.read(|app| entry.text_to_change(app)).expect("the document has a text");
        let change = text.change(edits);

        // Assert
        assert!(change.is_err(), "{case}");
    }
    assert_eq!(fixture.text(), TEXT);
}
