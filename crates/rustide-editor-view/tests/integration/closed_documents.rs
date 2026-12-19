//! Integration tests for what completion does for an agent in a document that is closed to it (GITBASE-098, MCPOPTIONS-054): the user has opened a file from
//! the folder of Rustide's settings. What completion writes often arrives only after the command has returned.

use std::{fs, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    CompletionInsertion, CompletionItem,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_user_interface::CommandDispatcher;
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The text of the file, whose word one item completes.
const TEXT: &str = "Wat";

/// The text with the word completed.
const COMPLETED: &str = "Water";

/// Who runs the commands, with the text that is there in the end.
const CASES: [(CommandOrigin, &str); 2] = [(CommandOrigin::Agent(None), TEXT), (CommandOrigin::User, COMPLETED)];

/// A shell in which the user has opened a C# file from the folder of Rustide's settings, with the caret behind its only word.
struct ClosedDocument {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which offers one item and answers when the test says so.
    service: Arc<FakeLanguageService>,
    /// The folder of Rustide's settings.
    _settings_folder: TempDir,
}

impl ClosedDocument {
    /// Opens the document. The language service offers an item that is inserted as `insertion` says.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the file could not be set up.
    fn open(insertion: CompletionInsertion) -> Result<Self, String> {
        let settings_folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let path = settings_folder.path().join("Garden.cs");
        fs::write(&path, TEXT).map_err(|error| error.to_string())?;
        let fixture = EditorFixture::with_settings_folder(Some(settings_folder.path()))?;
        let service = Arc::new(FakeLanguageService::default());
        service.offer_completions(vec![water(insertion)]);
        fixture.classify_csharp_semantically_with(&service);
        fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
        fixture.run("editor.set-selection", &[("anchor", &TEXT.len().to_string())]);
        Ok(Self { fixture, service, _settings_folder: settings_folder })
    }

    /// Runs the command `id` for `origin`, without naming the document.
    fn run_for(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let arguments = CommandArguments::default();
        let outcome = self
            .fixture
            .context
            .update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app)));
        self.fixture.wait_for_completion();
        outcome
    }
}

/// Returns the item `Water`, which is inserted as `insertion` says.
fn water(insertion: CompletionInsertion) -> CompletionItem {
    CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed(COMPLETED.to_owned()),
        display_suffix: Override::Fixed(String::new()),
        secondary_text: Override::Fixed(String::new()),
        insertion: Override::Fixed(insertion),
        ..CompletionItemOverrides::default()
    })
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for a list that arrives after the command and completes the word by itself (COMPLETION-010).
#[test]
fn complete_word_when_the_only_item_arrives_later_should_complete_a_closed_document_for_a_person_only() {
    for (origin, expected) in CASES {
        // Arrange
        let document = ClosedDocument::open(CompletionInsertion::Text(COMPLETED.to_owned())).expect("the document opens");
        document.service.hold_completions();

        // Act
        let outcome = document.run_for(origin, "edit.complete-word");
        document.service.answer_completion(0);
        document.fixture.wait_for_completion();

        // Assert
        assert_eq!(document.fixture.text(), expected, "{origin:?}, outcome: {outcome:?}");
    }
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for a list that the user has opened, whose item an agent commits, also when its edits come from the language service
/// after the command (COMPLETION-023).
#[test]
fn commit_when_the_user_opened_the_list_should_write_into_a_closed_document_for_a_person_only() {
    for insertion in [CompletionInsertion::Text(COMPLETED.to_owned()), CompletionInsertion::Complex] {
        for (origin, expected) in CASES {
            // Arrange
            let document = ClosedDocument::open(insertion.clone()).expect("the document opens");
            document.service.hold_commits();
            document.run_for(CommandOrigin::User, "edit.list-members");
            let list = document.fixture.completion_list();

            // Act
            let outcome = document.run_for(origin, "completion.commit");
            document.service.answer_commit(0);
            document.fixture.wait_for_completion();

            // Assert
            assert!(list.is_object(), "{insertion:?}, {origin:?}: the list is open");
            assert_eq!(document.fixture.text(), expected, "{insertion:?}, {origin:?}, outcome: {outcome:?}");
        }
    }
}
