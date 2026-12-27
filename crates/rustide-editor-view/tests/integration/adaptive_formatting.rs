//! Integration tests for the setting that takes tabs or spaces from what a file uses already (EDITOR-143, OPTEDITOR-002).

use rustide_language::SymbolRelation;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{location, peek, peeking_shell_on},
};

/// Whether a file's own kind of indentation is used.
const SETTING: &str = "editor.adaptive-formatting";

/// Returns the kind of indentation that the bottom bar of `editor`, the state of one, tells.
fn indentation(editor: &Value) -> Option<&str> {
    editor.get("indentation").and_then(Value::as_str)
}

/// Covers EDITOR-143, EDITOR-047 and EDITOR-067: with the setting on, a file that is indented with tabs goes on with tabs; with it off, it gets spaces like
/// every other. An open document follows at once, and its text stays as it is.
#[test]
fn indent_when_the_setting_changes_should_write_what_the_file_uses_or_what_the_editor_uses() {
    let cases = [
        ("a file with tabs", "{\n\tone\n}\n", "TAB", "\t"),
        ("a file with spaces", "{\n    one\n}\n", "SPC", "    "),
        ("a file with neither", "one\n", "SPC", "    "),
    ];
    for (case, text, adapted, inserted) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Text.txt", text).expect("the file opens");

        // Act
        let by_default = fixture.state();
        fixture.choose_setting(SETTING, json!(false));
        let (switched_off, text_then) = (fixture.state(), fixture.text());
        fixture.run("editor.indent", &[]);
        let with_spaces = fixture.text();
        fixture.choose_setting(SETTING, json!(true));
        let switched_on = fixture.state();
        fixture.run("edit.undo", &[]);
        fixture.run("editor.indent", &[]);
        let adapted_text = fixture.text();

        // Assert
        assert_eq!([&by_default, &switched_off, &switched_on].map(indentation), [Some(adapted), Some("SPC"), Some(adapted)], "{case}");
        assert_eq!(text_then, text, "{case}: the setting changes no text");
        assert_eq!(with_spaces, format!("    {text}"), "{case}");
        assert_eq!(adapted_text, format!("{inserted}{text}"), "{case}");
    }
}

/// Covers EDITOR-143: a file that is opened while the setting is off gets spaces, and its own tabs as soon as the setting is on.
#[test]
fn open_when_the_setting_is_off_should_use_spaces_until_it_is_on() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.choose_setting(SETTING, json!(false));

    // Act
    fixture.open("Text.txt", "{\n\tone\n}\n").expect("the file opens");
    let opened = fixture.state();
    fixture.choose_setting(SETTING, json!(true));
    let switched_on = fixture.state();

    // Assert
    assert_eq!([&opened, &switched_on].map(indentation), [Some("SPC"), Some("TAB")]);
}

/// Covers EDITOR-143 and PEEK-006: the editor in a peek view follows too, for a file that it reads itself and for the text of the open document.
#[test]
fn peek_view_when_the_setting_changes_should_follow() {
    for is_open in [false, true] {
        // Arrange
        let (mut shell, service, _target) = peeking_shell_on("class Use { Target target; }\n").expect("the window can be set up");
        let text = "// first\n// second\nclass Target\n{\n\tint one;\n}\n";
        let tabbed = shell.fixture.file("Tabbed.cs", text).expect("the file can be written");
        service.set_symbol_locations(SymbolRelation::Definition, vec![location(&tabbed, 3, 7, 13)]);
        if is_open {
            shell.fixture.open("Tabbed.cs", text).expect("the file opens");
            shell.fixture.open("Use.cs", "class Use { Target target; }\n").expect("the file opens");
        }
        shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);

        // Act
        shell.run("edit.peek-definition", &[]);
        let seen = [true, false, true].map(|is_on| {
            shell.fixture.choose_setting(SETTING, json!(is_on));
            shell.draw();
            peek(&shell.fixture).get("editor").and_then(indentation).map(str::to_owned)
        });

        // Assert
        assert_eq!(seen, ["TAB", "SPC", "TAB"].map(|name| Some(name.to_owned())), "the file is open: {is_open}");
    }
}
