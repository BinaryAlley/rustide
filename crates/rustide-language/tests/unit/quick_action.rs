//! Unit tests for [`QuickActionList`].

use rustide_text::TextVersion;

use crate::{QuickAction, QuickActionId, QuickActionKind, QuickActionList, QuickActionListId};

/// Returns the action `id` for `kind` with a submenu of `children`.
fn action(id: u32, kind: QuickActionKind, children: Vec<QuickAction>) -> QuickAction {
    QuickAction { id: QuickActionId::new(id), title: format!("Action {id}"), group: 0, kind, diagnostic: None, children }
}

/// Returns the list of `actions`.
fn list(actions: Vec<QuickAction>) -> QuickActionList {
    QuickActionList { id: QuickActionListId::new(1), version: TextVersion::new(1), actions }
}

/// Covers QUICKACT-001: the most important action decides, wherever it is in the list, one in a submenu too.
#[test]
fn most_important_kind_when_there_are_several_kinds_should_be_the_first_of_error_warning_suggestion_and_refactoring() {
    // Arrange
    use QuickActionKind::{Error, Refactoring, Suggestion, Warning};
    let cases = [
        ("nothing", list(Vec::new()), None),
        ("only a refactoring", list(vec![action(1, Refactoring, Vec::new())]), Some(Refactoring)),
        ("a suggestion last", list(vec![action(1, Refactoring, Vec::new()), action(2, Suggestion, Vec::new())]), Some(Suggestion)),
        ("a warning first", list(vec![action(1, Warning, Vec::new()), action(2, Suggestion, Vec::new())]), Some(Warning)),
        ("an error in a submenu", list(vec![action(1, Warning, Vec::new()), action(2, Refactoring, vec![action(3, Error, Vec::new())])]), Some(Error)),
    ];

    for (case, listed, expected) in cases {
        // Act
        let kind = listed.most_important_kind();

        // Assert
        assert_eq!(kind, expected, "case: {case}");
    }
}

/// Covers QUICKACT-007: an action of a submenu is found like one of the menu.
#[test]
fn action_when_it_is_in_a_submenu_should_be_found() {
    // Arrange
    let refactoring = QuickActionKind::Refactoring;
    let listed = list(vec![action(4, refactoring, vec![action(7, refactoring, vec![action(9, refactoring, Vec::new())])]), action(5, refactoring, Vec::new())]);

    for (id, expected) in [(4, Some("Action 4")), (9, Some("Action 9")), (5, Some("Action 5")), (6, None)] {
        // Act
        let found = listed.action(QuickActionId::new(id));

        // Assert
        assert_eq!(found.map(|action| action.title.as_str()), expected, "action {id}");
    }
}
