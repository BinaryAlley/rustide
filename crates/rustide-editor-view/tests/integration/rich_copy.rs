//! Integration tests for copying text with its colors (EDITOR-145, OPTEDITOR-002). They hand in a clipboard of their own and never touch that of the desktop.

use std::{io, sync::Arc, time::Duration};

use parking_lot::Mutex;
use rustide_editor_view::{RichClipboard, use_rich_clipboard};
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use rustide_theme::Theme;
#[cfg(windows)]
use serde_json::json;

use crate::editor_fixture::EditorFixture;

/// Whether copied text keeps its colors.
#[cfg(windows)]
const SETTING: &str = "editor.copy-rich-text";

/// How long a text may be for that.
#[cfg(windows)]
const MAXIMUM_LENGTH: &str = "editor.rich-text-maximum-length";

/// A clipboard that remembers what it was given.
#[derive(Debug, Default)]
struct RecordingClipboard {
    /// Each plain text with its colored form, oldest first.
    given: Mutex<Vec<(String, String)>>,
    /// Whether it refuses everything.
    is_broken: bool,
}

impl RichClipboard for RecordingClipboard {
    fn add_html(&self, text: &str, html: &str) -> io::Result<()> {
        self.given.lock().push((text.to_owned(), html.to_owned()));
        if self.is_broken { Err(io::Error::other("the clipboard is in use")) } else { Ok(()) }
    }
}

/// Returns the editor with `Shop.cs` open on `text`, in which every `class` is a keyword, and the clipboard that gets the colors.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file not be opened.
fn editor_on(text: &str, is_broken: bool) -> Result<(EditorFixture, Arc<RecordingClipboard>), String> {
    let fixture = EditorFixture::new()?;
    let classifier = Arc::new(FakeClassifier::default());
    classifier.classify_word("class", Classification::KEYWORD);
    fixture.classify_csharp_with(&classifier);
    let clipboard = Arc::new(RecordingClipboard { is_broken, ..RecordingClipboard::default() });
    let used: Arc<dyn RichClipboard> = Arc::<RecordingClipboard>::clone(&clipboard);
    fixture.context.update(|app| use_rich_clipboard(app, used));
    fixture.open("Shop.cs", text)?;
    fixture.wait_for_classifications();
    Ok((fixture, clipboard))
}

/// Selects the bytes from `anchor` to `head` and runs the command `id`.
fn run_on(fixture: &EditorFixture, anchor: usize, head: usize, id: &'static str) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    fixture.run(id, &[]);
    fixture.settle();
}

/// Returns `text` in the color of keywords.
fn keyword(text: &str) -> String {
    let color = Theme::dark().classification_styles.style_for(Classification::KEYWORD.name()).map_or(0, |style| style.color.to_rgba());
    format!("<span style=\"color:#{:06x}\">{text}</span>", color >> 8)
}

/// Returns the text on the clipboard of the test.
fn plain_text(fixture: &EditorFixture) -> Option<String> {
    fixture.context.read_from_clipboard().and_then(|item| item.text())
}

/// Covers EDITOR-145: Copy and Cut give the plain text as always and, beside it, the same text in the colors of the editor, with what HTML gives a meaning
/// written so that it stays text.
#[test]
fn copy_when_the_setting_is_on_should_also_give_the_text_in_its_colors() {
    for id in ["edit.copy", "edit.cut"] {
        // Arrange
        let (fixture, clipboard) = editor_on("class A<B> & \"c\"\n  class D\n", false).expect("the editor can be set up");

        // Act
        run_on(&fixture, 1, 24, id);

        // Assert
        let text = "lass A<B> & \"c\"\n  class";
        assert_eq!(plain_text(&fixture).as_deref(), Some(text), "{id}");
        let given = clipboard.given.lock().clone();
        assert_eq!(given.len(), 1, "{id}");
        let (plain, html) = given.first().cloned().unwrap_or_default();
        assert_eq!(plain, text, "{id}");
        let expected = format!("{} A&lt;B&gt; &amp; &quot;c&quot;<br>  {}", keyword("lass"), keyword("class"));
        assert!(html.contains(&expected), "{id}: {html}");
        assert!(html.contains("white-space:pre") && html.contains(Theme::dark().fonts.editor_family), "{id}: {html}");
    }
}

/// Covers EDITOR-145 and EDITOR-071: a whole line that is copied, cut, or cut with Cut Line has its colors and its line break.
#[test]
fn copy_when_nothing_is_selected_should_give_the_whole_line_in_its_colors() {
    for id in ["edit.copy", "edit.cut", "edit.line-cut"] {
        // Arrange
        let (fixture, clipboard) = editor_on("x\nclass A", false).expect("the editor can be set up");

        // Act
        run_on(&fixture, 3, 3, id);

        // Assert
        let given = clipboard.given.lock().clone();
        let (plain, html) = given.first().cloned().unwrap_or_default();
        assert_eq!((given.len(), plain.as_str()), (1, "class A\n"), "{id}");
        assert!(html.contains(&format!("{} A<br>", keyword("class"))), "{id}: {html}");
    }
}

/// Covers EDITOR-145 and EDITOR-101: the texts of several carets are on lines of their own, as in the plain text.
#[test]
fn copy_when_there_are_several_selections_should_put_each_on_a_line() {
    // Arrange
    let (fixture, clipboard) = editor_on("class A\nclass B", false).expect("the editor can be set up");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.run("editor.column-extend-down", &[]);
    fixture.run("editor.column-extend-line-end", &[]);

    // Act
    fixture.run("edit.copy", &[]);
    fixture.settle();

    // Assert
    let html = clipboard.given.lock().first().map_or_default(|(_, html)| html.clone());
    assert!(html.contains(&format!("{0} A<br>{0} B", keyword("class"))), "{html}");
}

/// Covers EDITOR-145: with the setting off, and for a text with more characters than the greatest length, there is only the plain text. Both settings count at
/// once. Other systems have neither setting, since nothing can be given to their clipboards.
#[cfg(windows)]
#[test]
fn copy_when_the_settings_do_not_allow_colors_should_give_only_the_plain_text() {
    let cases = [
        ("off", json!(false), json!(10_240), 0),
        ("too long", json!(true), json!(4), 0),
        ("just long enough, by characters", json!(true), json!(5), 1),
        ("on", json!(true), json!(10_240), 1),
    ];
    for (case, is_on, maximum, expected) in cases {
        // Arrange
        let (fixture, clipboard) = editor_on("äöüßé rest", false).expect("the editor can be set up");
        fixture.choose_setting(SETTING, is_on);
        fixture.choose_setting(MAXIMUM_LENGTH, maximum);

        // Act
        run_on(&fixture, 0, 10, "edit.copy");

        // Assert
        assert_eq!((plain_text(&fixture).as_deref(), clipboard.given.lock().len()), (Some("äöüßé"), expected), "{case}");
    }
}

/// Covers EDITOR-145: while another program has the clipboard, the colors are offered again after a moment, but not for ever.
#[test]
fn copy_when_the_clipboard_is_in_use_should_offer_the_colors_again() {
    // Arrange
    let (fixture, clipboard) = editor_on("class A", true).expect("the editor can be set up");
    run_on(&fixture, 0, 5, "edit.copy");
    let mut offers = vec![clipboard.given.lock().len()];

    // Act
    for _ in 0..30 {
        fixture.context.executor().advance_clock(Duration::from_secs(1));
        fixture.context.run_until_parked();
        offers.push(clipboard.given.lock().len());
    }

    // Assert
    assert!(offers.first() < offers.last(), "{offers:?}");
    assert_eq!(offers.get(20), offers.last(), "{offers:?}");
}

/// Covers EDITOR-145: a clipboard that does not take the colors leaves the plain text, which is what Rustide pastes.
#[test]
fn paste_when_the_colors_could_not_be_given_should_paste_the_plain_text() {
    // Arrange
    let (fixture, clipboard) = editor_on("class A", true).expect("the editor can be set up");

    // Act
    run_on(&fixture, 0, 5, "edit.copy");
    run_on(&fixture, 7, 7, "edit.paste");

    // Assert
    assert!(!clipboard.given.lock().is_empty());
    assert_eq!(fixture.text(), "class Aclass");
}
