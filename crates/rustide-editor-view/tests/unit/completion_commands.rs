//! Unit tests for the completion list's command table.

use std::collections::HashSet;

use rustide_commands::shortcut_keystrokes;
use rustide_language::CompletionItemKind;

use crate::{
    completion_commands::{CompletionAction, LIST_KEY_CONTEXT, completion_commands},
    editor_commands::{EDITOR_COMMANDS, KEY_CONTEXT},
};

#[test]
fn completion_commands_when_listed_should_have_unique_ids_and_bindable_shortcuts_in_the_editor() {
    // Act
    let commands = completion_commands();

    // Assert
    let ids: HashSet<_> = commands.iter().map(|(command, _)| command.id).collect();
    assert_eq!(ids.len(), commands.len(), "every id is unique");
    assert!(commands.iter().all(|(command, _)| command.parameters.iter().any(|parameter| parameter.name == "path")));
    assert!(commands.iter().all(|(command, _)| matches!(command.shortcut_context, Some(context) if context == KEY_CONTEXT || context == LIST_KEY_CONTEXT)));
    assert!(commands.iter().filter_map(|(command, _)| command.shortcut).all(|shortcut| shortcut_keystrokes(shortcut).is_some()), "every shortcut can be bound");
    assert!(commands.iter().all(|(command, _)| EDITOR_COMMANDS.iter().all(|(id, ..)| command.id.as_str() != *id)), "no id is an editor command's");
}

#[test]
fn completion_commands_when_listed_should_have_a_filter_for_every_kind_the_filter_bar_shows() {
    // Arrange
    let kinds_in_bar = [
        CompletionItemKind::Namespace,
        CompletionItemKind::Class,
        CompletionItemKind::Structure,
        CompletionItemKind::Interface,
        CompletionItemKind::Enum,
        CompletionItemKind::Delegate,
        CompletionItemKind::Constant,
        CompletionItemKind::Field,
        CompletionItemKind::Event,
        CompletionItemKind::Property,
        CompletionItemKind::Method,
        CompletionItemKind::ExtensionMethod,
        CompletionItemKind::LocalOrParameter,
        CompletionItemKind::Keyword,
        CompletionItemKind::Snippet,
        CompletionItemKind::EnumMember,
    ];

    // Act
    let filtered: HashSet<CompletionItemKind> =
        completion_commands().into_iter().filter_map(|(_, action)| if let CompletionAction::Filter(kind) = action { Some(kind) } else { None }).collect();

    // Assert
    assert_eq!(filtered, kinds_in_bar.into_iter().collect::<HashSet<_>>());
}
