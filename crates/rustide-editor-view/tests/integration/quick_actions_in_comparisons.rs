//! Integration tests for quick actions in documents that comparisons show (specs/editor/quick-actions.md, QUICKACT-010, QUICKACT-012 and QUICKACT-028;
//! specs/editor/comparison.md, COMPARE-049): the preview, two comparisons of one file, a comparison beside a tab, one that is closed meanwhile, and a change
//! that does not go through.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Entity, Focusable as _, VisualTestContext};
use rustide_editor::EditorModel;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, QuickActionChanges, Utf16Place, fixtures::FakeLanguageService};
use rustide_text::{ComparedSide, TextEncoding, TextVersion};
use rustide_workspace::TextFile;

use crate::{
    comparison_document::{compare, open_main_window, side},
    editor_fixture::EditorFixture,
    quick_action_menu::{ADDED, HASH_OF_NOTHING, actions, change_at_start, open_document, status_bar, text_of_call},
    quick_actions::wait,
};

/// The text of the file.
const NOW: &str = "\nclass New\n{\n}\n";

/// The earlier text of the file.
const EARLIER: &str = "\nclass Old\n{\n}\n";

/// A comparison in front, with the keyboard in the text of a file that has no tab.
struct Compared {
    /// The editor.
    fixture: EditorFixture,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The window.
    window: VisualTestContext,
    /// The file.
    file: PathBuf,
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
}

impl Compared {
    /// Opens the comparison.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn new() -> Result<Self, String> {
        let mut fixture = EditorFixture::new()?;
        let service = Arc::new(FakeLanguageService::default());
        service.offer_quick_actions(actions());
        fixture.classify_csharp_semantically_with(&service);
        let (file, comparison) = compare(&fixture, EARLIER, NOW)?;
        let window = open_main_window(&mut fixture, &comparison)?;
        fixture.wait_for_structure();
        wait(&fixture, 250);
        Ok(Self { fixture, service, window, file, comparison })
    }

    /// Opens another comparison of the same file, in front of the first one, which keeps its tab, and returns it.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn compare_again(&self) -> Result<Entity<ComparisonDocument>, String> {
        let again = ComparisonWithFile {
            earlier_path: self.file.clone(),
            file: self.file.clone(),
            earlier_version: "b2c3d4e5".into(),
            earlier_text: TextFile { text: "\nclass Older\n{\n}\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        };
        let first = self.tab_of(&self.comparison);
        let kept = self.fixture.context.update(|app| self.fixture.documents.update(app, |documents, context| documents.keep_open(&first, context)));
        kept.map_err(|error| error.to_string())?;
        self.fixture.context.update(|app| again.open(app))?;
        self.fixture.wait_for_structure();
        let active = self.fixture.context.read(|app| self.fixture.documents.read(app).active().map(|entry| entry.view().clone()));
        active.and_then(|view| view.downcast().ok()).ok_or_else(|| "the second comparison is not in front".to_owned())
    }

    /// Opens the menu, chooses its first action and answers with `changes`, which are not worked in yet.
    fn choose_first(&mut self, changes: Vec<ChangedFile>) {
        for key in ["ctrl-.", "enter"] {
            self.window.simulate_keystrokes(key);
            self.window.run_until_parked();
        }
        self.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(changes)));
    }

    /// Returns which text of the file the language service has.
    fn known_text(&self) -> ChangedText {
        let version = self.fixture.context.read(|app| self.comparison.read(app).document().read(app).model().map(EditorModel::version));
        ChangedText::Open(version.unwrap_or_default())
    }

    /// Closes the tab at `path`.
    ///
    /// # Errors
    ///
    /// Returns why the tab could not be closed.
    fn close(&self, path: &Path) -> Result<(), String> {
        let closed = self.fixture.context.update(|app| self.fixture.documents.update(app, |documents, context| documents.close(path, context)));
        self.fixture.wait_for_structure();
        closed.map_err(|error| error.to_string())
    }

    /// Returns the text at the right of `comparison`.
    fn text_in(&self, comparison: &Entity<ComparisonDocument>) -> String {
        side(&self.fixture, comparison, ComparedSide::Right).map_or_default(|(text, ..)| text)
    }

    /// Returns the path of the tab of `comparison`.
    fn tab_of(&self, comparison: &Entity<ComparisonDocument>) -> PathBuf {
        let id = comparison.entity_id();
        let find = |entries: Vec<rustide_user_interface::DocumentEntry>| entries.into_iter().find(|entry| entry.view().entity_id() == id);
        self.fixture
            .context
            .read(|app| find(self.fixture.documents.read(app).documents().into_iter().cloned().collect()))
            .map_or_default(|entry| entry.path().to_path_buf())
    }

    /// Returns the text of the file's document and whether it has unsaved changes, or `None` when it is not open other than in comparisons.
    fn in_tab(&self) -> Option<(String, bool)> {
        open_document(&self.fixture, "Sample.cs")
    }

    /// Returns whether the file has a tab of its own.
    fn has_tab(&self) -> bool {
        self.fixture.context.read(|app| self.fixture.documents.read(app).has_tab(&self.file))
    }
}

/// Covers QUICKACT-010 with COMPARE-049: a row that rests in a comparison has its preview, as in the tab of the document.
#[test]
fn menu_when_a_row_rests_in_a_comparison_should_show_its_preview() {
    // Arrange
    let mut shell = Compared::new().expect("the comparison opens");
    shell.window.simulate_keystrokes("ctrl-.");
    shell.window.run_until_parked();
    wait(&shell.fixture, 250);
    let asked = shell.service.quick_action_changes_calls().len();
    let change = change_at_start(&shell.file, text_of_call(&shell.service, 0));

    // Act
    shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));

    // Assert
    shell.fixture.settle();
    shell.window.run_until_parked();
    assert_eq!(asked, 1, "the changes are asked for");
    assert!(shell.window.debug_bounds("quick-action-preview").is_some(), "the menu has no preview");
}

/// Covers QUICKACT-010 with COMPARE-049: the preview is also there in a comparison that was opened after the document had been typed in, so that its editor
/// is younger than the text.
#[test]
fn menu_when_the_document_was_edited_before_it_was_compared_should_show_its_preview() {
    // Arrange
    let mut shell = Compared::new().expect("the comparison opens");
    for typed in ["a", "b", "c"] {
        shell.window.simulate_input(typed);
        shell.window.run_until_parked();
    }
    let again = shell.compare_again().expect("the second comparison opens");
    shell.window.update(|window, app| window.focus(&again.focus_handle(app), app));
    shell.window.run_until_parked();
    wait(&shell.fixture, 250);
    shell.window.simulate_keystrokes("ctrl-.");
    shell.window.run_until_parked();
    wait(&shell.fixture, 250);
    let asked = shell.service.quick_action_changes_calls().len();
    let change = change_at_start(&shell.file, shell.known_text());

    // Act
    shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));

    // Assert
    shell.fixture.settle();
    shell.window.run_until_parked();
    assert_eq!(asked, 1, "the changes are asked for");
    assert_ne!(shell.known_text(), ChangedText::Open(TextVersion::default()), "the document was edited");
    assert!(shell.window.debug_bounds("quick-action-preview").is_some(), "the menu has no preview");
}

/// Covers QUICKACT-028 with COMPARE-049: after an action that did not go through, nothing is unsaved, and the first text typed in the comparison is found
/// as an unsaved document, so that it can be saved, without a tab.
#[test]
fn type_when_an_action_in_a_comparison_failed_before_should_keep_the_unsaved_text() {
    // Arrange
    let mut shell = Compared::new().expect("the comparison opens");
    let edits = vec![ChangedPlace { range: Utf16Place::new(900)..Utf16Place::new(901), text: String::new() }];
    let change = ChangedFile { edits, ..change_at_start(&shell.file, shell.known_text()) };
    shell.choose_first(vec![change]);
    shell.fixture.settle();
    let after_failure = shell.in_tab();

    // Act
    shell.window.simulate_input("ab");

    // Assert
    shell.fixture.settle();
    let text = shell.text_in(&shell.comparison);
    assert_eq!(after_failure, None);
    assert_ne!(text, NOW);
    assert_eq!(shell.in_tab(), Some((text, true)), "the unsaved text is not found");
    assert!(!shell.has_tab());
}

/// Covers QUICKACT-012 and COMPARE-049: a file that two comparisons show is changed once, in both, and when both close unasked it gets a tab with the
/// unsaved text and its undo.
#[test]
fn apply_when_two_comparisons_show_the_file_should_change_it_once_and_keep_it() {
    // Arrange
    let mut shell = Compared::new().expect("the comparison opens");
    let change = change_at_start(&shell.file, shell.known_text());
    let first = shell.comparison.clone();
    let second = shell.compare_again().expect("the second comparison opens");
    shell.window.update(|window, app| window.focus(&second.focus_handle(app), app));
    shell.window.run_until_parked();
    wait(&shell.fixture, 250);

    // Act
    shell.choose_first(vec![change]);

    // Assert
    shell.fixture.settle();
    let changed = format!("{ADDED}{NOW}");
    assert_eq!([shell.text_in(&first), shell.text_in(&second)], [changed.clone(), changed.clone()], "{}", status_bar(&shell.fixture));
    assert!(!shell.has_tab());
    for comparison in [&first, &second] {
        assert_eq!(shell.close(&shell.tab_of(comparison)), Ok(()));
    }
    assert_eq!(shell.in_tab(), Some((changed, true)), "the unsaved text is gone");
    assert!(shell.has_tab(), "nothing shows the unsaved text");
    shell.fixture.open("Sample.cs", NOW).expect("the tab is shown");
    shell.fixture.run("edit.undo", &[]);
    shell.fixture.settle();
    assert_eq!(shell.in_tab(), Some((NOW.to_owned(), false)), "the action cannot be taken back");
}

/// Covers QUICKACT-028 with COMPARE-049: a document whose comparison is closed while another file of the action is read is in the way, and neither file is
/// changed or left open.
#[test]
fn apply_when_the_comparison_is_closed_meanwhile_should_change_no_file() {
    // Arrange
    let mut shell = Compared::new().expect("the comparison opens");
    let closed_file = shell.fixture.file("Shelf.cs", "").expect("the file can be written");
    let change = change_at_start(&shell.file, shell.known_text());
    let of_closed = change_at_start(&closed_file, ChangedText::Closed(HASH_OF_NOTHING.to_owned()));
    let tab = shell.tab_of(&shell.comparison);
    shell.choose_first(vec![change, of_closed]);

    // Act
    let closed = shell.close(&tab);

    // Assert
    shell.fixture.settle();
    assert_eq!(closed, Ok(()));
    let is_whole = |text: &(String, bool)| text.0 == format!("{ADDED}{NOW}") && text.1;
    let (compared, other) = (shell.in_tab(), open_document(&shell.fixture, "Shelf.cs"));
    let is_all = compared.as_ref().is_some_and(is_whole) && other == Some((ADDED.to_owned(), true));
    assert!(is_all || (compared.is_none() && other.is_none()), "changed in part: {compared:?}, {other:?}, {}", status_bar(&shell.fixture));
}
