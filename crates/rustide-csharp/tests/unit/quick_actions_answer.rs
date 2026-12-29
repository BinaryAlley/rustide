//! Unit tests for [`action_list`] and [`action_changes`].

use std::env;

use rustide_host_protocol::{
    DocumentChange, FileEdits, FixAllScope, NewNamePlace, QuickAction as ProtocolQuickAction, QuickActionChangesOutcome,
    QuickActionDiagnostic as ProtocolQuickActionDiagnostic, QuickActionKind as ProtocolQuickActionKind, QuickActionListId as ProtocolQuickActionListId,
    QuickActionNumber, QuickActionObstacle as ProtocolQuickActionObstacle, QuickActionsOutcome, Utf16Offset,
};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, NewName, QuickAction, QuickActionChanges, QuickActionDiagnostic, QuickActionId,
    QuickActionKind, QuickActionList, QuickActionListId, QuickActionObstacle, Utf16Place,
};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use super::{action_changes, action_list};

/// A text in which bytes and code units differ.
const TEXT: &str = "é𝄞 abc";

/// Returns [`TEXT`] at version 4.
fn snapshot() -> TextSnapshot {
    TextSnapshot::new(TEXT, TextVersion::new(4))
}

/// Returns the refactoring `number` with a submenu of `children`.
fn refactoring(number: u32, children: Vec<ProtocolQuickAction>) -> ProtocolQuickAction {
    ProtocolQuickAction {
        action: QuickActionNumber::new(number),
        title: "Inline".to_owned(),
        group: 3,
        kind: ProtocolQuickActionKind::Refactoring,
        diagnostic: None,
        fix_all_scopes: Vec::new(),
        children,
    }
}

/// Returns the fix `number` of an error at the code units from `start` to `end`.
fn fix(number: u32, start: u32, end: u32) -> ProtocolQuickAction {
    let diagnostic = ProtocolQuickActionDiagnostic {
        id: "CS0246".to_owned(),
        message: "It is missing.".to_owned(),
        start: Utf16Offset::new(start),
        end: Utf16Offset::new(end),
    };
    ProtocolQuickAction {
        kind: ProtocolQuickActionKind::Error,
        diagnostic: Some(diagnostic),
        fix_all_scopes: vec![FixAllScope::Document],
        ..refactoring(number, Vec::new())
    }
}

/// Returns the answer with `actions`.
fn listed(actions: Vec<ProtocolQuickAction>) -> QuickActionsOutcome {
    QuickActionsOutcome::Listed { list: ProtocolQuickActionListId::new(9), actions }
}

/// Returns the entry for the file `name` in the folder for temporary files, with `edits` of the code units from the first to the second number.
fn file(name: &str, version: Option<u64>, text_hash: Option<String>, edits: &[(u32, u32)]) -> FileEdits {
    let edit = |(start, end): &(u32, u32)| DocumentChange { start: Utf16Offset::new(*start), end: Utf16Offset::new(*end), text: "new".to_owned() };
    FileEdits { path: env::temp_dir().join(name).to_string_lossy().into_owned(), version, text_hash, edits: edits.iter().map(edit).collect() }
}

/// Covers QUICKACT-023: everything of the list is taken over in its order, with places in bytes.
#[test]
fn action_list_when_it_fits_the_text_should_take_over_all_actions_with_their_submenus() {
    // Act
    let list = action_list(&snapshot(), listed(vec![fix(1, 4, 7), refactoring(2, vec![refactoring(5, Vec::new())])]));

    // Assert
    let own = |id: u32, children: Vec<QuickAction>| QuickAction {
        id: QuickActionId::new(id),
        title: "Inline".to_owned(),
        group: 3,
        kind: QuickActionKind::Refactoring,
        diagnostic: None,
        children,
    };
    let diagnostic = QuickActionDiagnostic { id: "CS0246".to_owned(), message: "It is missing.".to_owned(), range: ByteOffset::new(7)..ByteOffset::new(10) };
    let first = QuickAction { kind: QuickActionKind::Error, diagnostic: Some(diagnostic), ..own(1, Vec::new()) };
    let actions = vec![first, own(2, vec![own(5, Vec::new())])];
    assert_eq!(list, Ok(QuickActionList { id: QuickActionListId::new(9), version: TextVersion::new(4), actions }));
}

/// Covers QUICKACT-028: a list is refused as a whole.
#[test]
fn action_list_when_something_in_it_cannot_be_right_should_refuse_all_of_it() {
    // Arrange
    let many = |count: u32| (1..=count).map(|number| refactoring(number, Vec::new())).collect::<Vec<_>>();
    let with_title = |length: usize| ProtocolQuickAction { title: "𝄞".repeat(length / 2), ..refactoring(1, Vec::new()) };
    let with_message = |length: usize| {
        let mut action = fix(1, 4, 7);
        if let Some(diagnostic) = &mut action.diagnostic {
            diagnostic.message = "a".repeat(length);
        }
        action
    };
    let levels = |count: u32| (1..count).fold(refactoring(count, Vec::new()), |inner, number| refactoring(number, vec![inner]));
    let cases = [
        ("a number twice", vec![refactoring(1, Vec::new()), refactoring(1, Vec::new())], false),
        ("a number again in a submenu", vec![refactoring(1, vec![refactoring(1, Vec::new())])], false),
        ("a place that ends past the text", vec![fix(1, 4, 8)], false),
        ("a place that is the end of the text", vec![fix(1, 7, 7)], true),
        ("a place inside a character", vec![fix(1, 2, 4)], false),
        ("a place with its end before its start", vec![fix(1, 5, 4)], false),
        ("a place at the largest numbers", vec![fix(1, u32::MAX, u32::MAX)], false),
        ("200 actions", many(200), true),
        ("201 actions", many(201), false),
        ("201 actions with those of a submenu", vec![refactoring(0, many(200))], false),
        ("three levels", vec![levels(3)], true),
        ("four levels", vec![levels(4)], false),
        ("a title of 1,000 code units", vec![with_title(1_000)], true),
        ("a title of 1,002 code units", vec![with_title(1_002)], false),
        ("a message of 10,000 code units", vec![with_message(10_000)], true),
        ("a message of 10,001 code units", vec![with_message(10_001)], false),
    ];

    for (case, actions, is_accepted) in cases {
        // Act
        let list = action_list(&snapshot(), listed(actions));

        // Assert
        let is_refused = matches!(list, Err(LanguageServiceError::Failed { .. }));
        assert_eq!((list.is_ok(), is_refused), (is_accepted, !is_accepted), "case: {case}");
    }
}

/// Covers QUICKACT-023: how a request ended is told apart.
#[test]
fn action_list_when_the_request_was_cancelled_or_failed_should_say_so() {
    // Arrange
    let failed = LanguageServiceError::Failed { message: "no".to_owned() };
    let cases = [(QuickActionsOutcome::Cancelled {}, LanguageServiceError::Outdated), (QuickActionsOutcome::Failed { message: "no".to_owned() }, failed)];

    for (outcome, expected) in cases {
        // Act
        let list = action_list(&snapshot(), outcome);

        // Assert
        assert_eq!(list, Err(expected));
    }
}

/// Covers QUICKACT-025: the edits of open and closed files are taken over, those of files that are not known here too.
#[test]
fn action_changes_when_they_are_in_order_should_take_over_all_files() {
    // Arrange
    let hash = "0a".repeat(32);
    let files = vec![file("Use.cs", Some(4), None, &[(0, 1), (3, 3)]), file("Other.cs", None, Some(hash.clone()), &[(500, 700)])];

    // Act
    let changes =
        action_changes(&env::temp_dir().join("Use.cs"), &snapshot(), QuickActionChangesOutcome::Changes { files, warnings: Vec::new(), new_name: None });

    // Assert
    let place = |start: u32, end: u32| ChangedPlace { range: Utf16Place::new(start)..Utf16Place::new(end), text: "new".to_owned() };
    let expected = vec![
        ChangedFile { path: env::temp_dir().join("Use.cs"), text: ChangedText::Open(TextVersion::new(4)), edits: vec![place(0, 1), place(3, 3)] },
        ChangedFile { path: env::temp_dir().join("Other.cs"), text: ChangedText::Closed(hash), edits: vec![place(500, 700)] },
    ];
    assert_eq!(changes, Ok(QuickActionChanges::Files(expected)));
}

/// Covers QUICKACT-028: the place of a new name is taken over when it is in a file that changes, and within the new text of the document; otherwise the whole
/// answer is refused. The new text of the document has 12 code units.
#[test]
fn action_changes_when_there_is_a_new_name_should_check_its_place() {
    for (name, position, is_accepted) in
        [("Use.cs", 0, true), ("Use.cs", 11, true), ("Use.cs", 12, false), ("Use.cs", u32::MAX, false), ("Other.cs", 900, true), ("Third.cs", 0, false)]
    {
        // Arrange
        let path = env::temp_dir().join(name);
        let files = vec![file("Use.cs", Some(4), None, &[(0, 1), (3, 3)]), file("Other.cs", None, Some("0a".repeat(32)), &[(500, 700)])];
        let place = NewNamePlace { path: path.to_string_lossy().into_owned(), position: Utf16Offset::new(position) };
        let outcome = QuickActionChangesOutcome::Changes { files, warnings: Vec::new(), new_name: Some(place) };

        // Act
        let changes = action_changes(&env::temp_dir().join("Use.cs"), &snapshot(), outcome);

        // Assert
        let found = match changes {
            Ok(QuickActionChanges::FilesWithNewName { files: found_files, new_name }) => Some((found_files.len(), new_name)),
            Ok(QuickActionChanges::Files(_) | QuickActionChanges::Nothing | QuickActionChanges::NotPossible(_) | QuickActionChanges::Expired) | Err(_) => None,
        };
        let expected = is_accepted.then(|| (2, NewName { path, position: Utf16Place::new(position) }));
        assert_eq!(found, expected, "{name} at {position}");
    }
}

/// Covers QUICKACT-028 and RENAME-033: changes are refused as a whole.
#[test]
fn action_changes_when_something_in_them_cannot_be_right_should_refuse_all_of_them() {
    // Arrange
    let hash = || Some("0a".repeat(32));
    let relative = FileEdits { path: "Use.cs".to_owned(), ..file("Use.cs", Some(4), None, &[]) };
    let many_files = (0..=10_000).map(|number| file(&format!("{number}.cs"), Some(1), None, &[])).collect();
    let cases = [
        ("a path that is not absolute", vec![relative]),
        ("a file twice", vec![file("Other.cs", Some(1), None, &[]), file("Other.cs", None, hash(), &[])]),
        ("a version and a hash", vec![file("Other.cs", Some(1), hash(), &[])]),
        ("neither a version nor a hash", vec![file("Other.cs", None, None, &[])]),
        ("a hash in upper case", vec![file("Other.cs", None, Some("0A".repeat(32)), &[])]),
        ("a hash that is too short", vec![file("Other.cs", None, Some("0a".repeat(31)), &[])]),
        ("another version of the document", vec![file("Use.cs", Some(3), None, &[])]),
        ("the document as a closed file", vec![file("Use.cs", None, hash(), &[])]),
        ("an edit past the text of the document", vec![file("Use.cs", Some(4), None, &[(4, 8)])]),
        ("an edit inside a character of the document", vec![file("Use.cs", Some(4), None, &[(2, 3)])]),
        ("an edit with its end before its start", vec![file("Other.cs", Some(1), None, &[(5, 4)])]),
        ("edits that overlap", vec![file("Other.cs", Some(1), None, &[(1, 5), (4, 6)])]),
        ("10,001 files", many_files),
        ("100,001 edits", vec![file("Other.cs", Some(1), None, &vec![(1, 1); 100_001])]),
    ];

    for (case, files) in cases {
        // Act
        let outcome = QuickActionChangesOutcome::Changes { files, warnings: Vec::new(), new_name: None };
        let changes = action_changes(&env::temp_dir().join("Use.cs"), &snapshot(), outcome);

        // Assert
        assert!(matches!(changes, Err(LanguageServiceError::Failed { .. })), "case: {case}");
    }
}

/// Covers QUICKACT-025: how a request ended is told apart.
#[test]
fn action_changes_when_there_are_none_should_say_why() {
    // Arrange
    let obstacle = |reason: ProtocolQuickActionObstacle| QuickActionChangesOutcome::NotPossible { reason };
    let not_possible = |reason: QuickActionObstacle| Ok(QuickActionChanges::NotPossible(reason));
    let failed = LanguageServiceError::Failed { message: "no".to_owned() };
    let cases = [
        (QuickActionChangesOutcome::Nothing {}, Ok(QuickActionChanges::Nothing)),
        (QuickActionChangesOutcome::Expired {}, Ok(QuickActionChanges::Expired)),
        (obstacle(ProtocolQuickActionObstacle::Files), not_possible(QuickActionObstacle::Files)),
        (obstacle(ProtocolQuickActionObstacle::Project), not_possible(QuickActionObstacle::Project)),
        (obstacle(ProtocolQuickActionObstacle::Other), not_possible(QuickActionObstacle::Other)),
        (obstacle(ProtocolQuickActionObstacle::TooMany), not_possible(QuickActionObstacle::TooMany)),
        (QuickActionChangesOutcome::Cancelled {}, Err(LanguageServiceError::Outdated)),
        (QuickActionChangesOutcome::Failed { message: "no".to_owned() }, Err(failed)),
    ];

    for (outcome, expected) in cases {
        // Act
        let changes = action_changes(&env::temp_dir().join("Use.cs"), &snapshot(), outcome);

        // Assert
        assert_eq!(changes, expected);
    }
}
