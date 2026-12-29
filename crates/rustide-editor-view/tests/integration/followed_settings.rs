//! Integration tests for the settings of the page Text Editor > General that every open editor follows (OPTEDITOR-001): what is drawn and done with each of
//! their values, in an editor by itself, in both panes of a split editor and in the editor of a peek view.

use rustide_theme::Theme;
use rustide_user_interface::{StateRegistry, to_color};
use serde_json::{Value, json};

use crate::{editor_fixture::EditorFixture, peek_definition::peeking_shell_on, text_surface_shell::SurfaceShell};

/// The box around the line of the caret.
const HIGHLIGHT_CURRENT_LINE: &str = "editor.highlight-current-line";

/// The lines that join the beginning and the end of a block.
const SHOW_STRUCTURE_GUIDE_LINES: &str = "editor.show-structure-guide-lines";

/// The marks of brackets, whose own tests are with these.
const AUTOMATIC_DELIMITER_HIGHLIGHTING: &str = "editor.automatic-delimiter-highlighting";

/// The colors of brackets by their level, whose own tests are with these.
const BRACE_PAIR_COLORIZATION: &str = "editor.brace-pair-colorization";

/// The wavy lines under errors, warnings and messages. What it draws is tested with a language that finds some, in `rustide-csharp`.
const SHOW_ERROR_SQUIGGLES: &str = "editor.show-error-squiggles";

/// The settings that are on or off, each with whether it is on by default.
const SWITCHES: [(&str, bool); 18] = [
    ("editor.select-subword-on-double-click", false),
    ("editor.cut-or-copy-line-without-selection", true),
    ("editor.track-changes", true),
    ("editor.surround-selections", true),
    ("editor.selection-margin", true),
    ("editor.indicator-margin", true),
    ("editor.drag-and-drop-text-editing", true),
    (HIGHLIGHT_CURRENT_LINE, true),
    (SHOW_STRUCTURE_GUIDE_LINES, true),
    ("editor.show-editing-context", true),
    ("editor.show-caret-position", true),
    ("editor.show-indentation", true),
    ("editor.show-line-endings", true),
    (AUTOMATIC_DELIMITER_HIGHLIGHTING, true),
    (BRACE_PAIR_COLORIZATION, false),
    (SHOW_ERROR_SQUIGGLES, true),
    ("editor.show-file-health-indicator", true),
    ("editor.follow-project-coding-conventions", true),
];

/// A text with blocks, whose first line has the name `Target` at byte 12.
const BLOCKS: &str = "class Use { Target target; }\nclass Shelf\n{\n    void Fill()\n    {\n        Count = 1;\n    }\n}\n";

/// Returns a window with [`BLOCKS`] in a split editor, and in one of its panes a peek view on another file with a block: three editors that are drawn.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
fn shell_with_three_editors() -> Result<SurfaceShell, String> {
    let (mut shell, _service, _target) = peeking_shell_on(BLOCKS)?;
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("window.split-editor", &[]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    Ok(shell)
}

/// Gives the setting `name` the value `value` and draws what came of it.
fn choose(shell: &mut SurfaceShell, name: &'static str, value: bool) {
    shell.fixture.choose_setting(name, json!(value));
    shell.draw();
}

/// Returns how many sides of boxes are drawn around the lines of carets.
fn caret_line_boxes(shell: &mut SurfaceShell) -> usize {
    let wanted = to_color(Theme::dark().colors.caret_line_border);
    shell.window.update(|window, _| window.painted_quads()).iter().filter(|quad| quad.border_color == wanted).count()
}

/// Covers OPTEDITOR-001 and OPTIONS-081: each setting has the default of the specification and its place on the page, and agents may change it.
#[test]
fn options_settings_when_read_should_have_the_defaults_and_the_page_of_the_specification() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();

    // Assert
    for (name, default) in SWITCHES {
        let setting = listed.as_array().into_iter().flatten().find(|setting| setting.get("name") == Some(&json!(name))).cloned().unwrap_or(Value::Null);
        assert_eq!((setting.get("value"), setting.get("default")), (Some(&json!(default)), Some(&json!(default))), "{name}");
        assert_eq!((setting.get("page"), setting.get("isForUserOnly")), (Some(&json!("text-editor.general")), Some(&json!(false))), "{name}");
    }
}

/// Covers EDITOR-032: without the setting no editor has a box around the line of its caret, and with it each has one again.
#[test]
fn highlight_current_line_when_changed_should_be_followed_by_every_editor_in_view() {
    // Arrange
    let mut shell = shell_with_three_editors().expect("the window can be set up");
    let before = caret_line_boxes(&mut shell);

    // Act
    choose(&mut shell, HIGHLIGHT_CURRENT_LINE, false);
    let without = caret_line_boxes(&mut shell);
    choose(&mut shell, HIGHLIGHT_CURRENT_LINE, true);

    // Assert
    assert!(before > 0, "the line of the caret has a box");
    assert_eq!((without, caret_line_boxes(&mut shell)), (0, before), "no editor has a box, or each that had one");
}

/// Covers EDITOR-020: without the setting no editor has guide lines, and with it they are where they were.
#[test]
fn show_structure_guide_lines_when_changed_should_be_followed_by_every_editor_in_view() {
    // Arrange
    let mut shell = shell_with_three_editors().expect("the window can be set up");
    let before = shell.painted(|colors| colors.structure_guide).len();

    // Act
    choose(&mut shell, SHOW_STRUCTURE_GUIDE_LINES, false);
    let without = shell.painted(|colors| colors.structure_guide).len();
    choose(&mut shell, SHOW_STRUCTURE_GUIDE_LINES, true);

    // Assert
    assert!(before > 0, "the blocks have guide lines");
    assert_eq!((without, shell.painted(|colors| colors.structure_guide).len()), (0, before));
}

/// Covers OPTEDITOR-001: an editor that opens after a setting was changed has it from the start, that of a document and that of a peek view.
#[test]
fn settings_when_changed_before_an_editor_opens_should_hold_for_it() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on(BLOCKS).expect("the window can be set up");
    choose(&mut shell, SHOW_STRUCTURE_GUIDE_LINES, false);
    choose(&mut shell, HIGHLIGHT_CURRENT_LINE, false);

    // Act
    shell.fixture.open("Later.cs", BLOCKS).expect("the file opens");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();

    // Assert
    assert!(shell.window.debug_bounds("editor-embedded").is_some(), "the peek view is drawn");
    assert_eq!((shell.painted(|colors| colors.structure_guide).len(), caret_line_boxes(&mut shell)), (0, 0));
}
