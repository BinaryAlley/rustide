//! Behavior tests for the settings that format C# code without being asked (FORMAT-010, FORMAT-011 and FORMAT-018 in specs/editor/formatting.md, OPTCSHARP-006
//! in specs/options/pages/text-editor-csharp.md), with a language host that the test plays.

use gpui::ClipboardItem;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, GroupPlace, OptionsEntry, Setting, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    diagnostics_shell::{DiagnosticsShell, place_of},
    scripted_host::ScriptedHost,
};

/// Whether typing formats code.
const WHEN_TYPING: Setting<bool> = Setting { name: "csharp.format-when-typing", default: true, description: "" };

/// Whether `;` formats its statement.
const ON_SEMICOLON: Setting<bool> = Setting { name: "csharp.format-statement-on-semicolon", default: true, description: "" };

/// Whether `}` formats its block.
const ON_CLOSING_BRACE: Setting<bool> = Setting { name: "csharp.format-block-on-closing-brace", default: true, description: "" };

/// Whether Enter between braces formats the block.
const ON_RETURN: Setting<bool> = Setting { name: "csharp.format-on-return", default: true, description: "" };

/// Whether pasted code is formatted.
const ON_PASTE: Setting<bool> = Setting { name: "csharp.format-on-paste", default: true, description: "" };

/// The settings with their labels, in the order of the page.
const SETTINGS: [(&Setting<bool>, &str); 5] = [
    (&WHEN_TYPING, "Automatically format when typing"),
    (&ON_SEMICOLON, "Automatically format statement on ;"),
    (&ON_CLOSING_BRACE, "Automatically format block on }"),
    (&ON_RETURN, "Automatically format on return"),
    (&ON_PASTE, "Automatically format on paste"),
];

/// Something that a person does.
#[derive(Debug, Clone, Copy)]
enum Input {
    /// Types a character.
    Character(&'static str),
    /// Presses Enter between the braces of a method.
    Enter,
    /// Pastes a statement.
    Paste,
}

/// Does `input` in a file that is open for nothing else, and returns how many requests to format it makes, with `setting` switched off if there is one. It
/// waits until `expected` requests came, and then a moment for more.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn requests_after(input: Input, setting: Option<&Setting<bool>>, expected: usize) -> Result<usize, String> {
    let text = "class Use\n{\n    void Read() {}\n    \n}\n";
    let opened = DiagnosticsShell::open(text)?;
    if let Some(setting) = setting {
        opened.choose(setting, false);
    }
    let free = place_of(text, "    \n}").start + 4;
    match input {
        Input::Character(character) => opened.replace(&(free..free), character),
        Input::Enter => {
            let between = place_of(text, "{}").start + 1;
            opened.select(&(between..between));
            opened.run_with("editor.new-line", &[]);
        }
        Input::Paste => {
            opened.select(&(free..free));
            opened.shell.context.write_to_clipboard(ClipboardItem::new_string("int  first=1;".to_owned()));
            opened.run_with("edit.paste", &[]);
        }
    }
    opened.shell.wait_until(|_| opened.host.received("formatRequest").len() >= expected);
    opened.shell.settle();
    Ok(opened.host.received("formatRequest").len())
}

/// Covers FORMAT-010: while a setting is off, what it is about formats nothing, and everything else still does. The one for typing also switches those for `;`
/// and `}`, but neither Enter nor a paste.
#[test]
fn choose_when_a_setting_is_off_should_format_only_after_the_others() {
    // Arrange
    let inputs = [Input::Character("{"), Input::Character(";"), Input::Character("}"), Input::Enter, Input::Paste];
    let cases: [(Option<&Setting<bool>>, [usize; 5]); 6] = [
        (None, [1, 1, 1, 1, 1]),
        (Some(&WHEN_TYPING), [0, 0, 0, 1, 1]),
        (Some(&ON_SEMICOLON), [1, 0, 1, 1, 1]),
        (Some(&ON_CLOSING_BRACE), [1, 1, 0, 1, 1]),
        (Some(&ON_RETURN), [1, 1, 1, 0, 1]),
        (Some(&ON_PASTE), [1, 1, 1, 1, 0]),
    ];

    for (setting, counts) in cases {
        for (input, expected) in inputs.into_iter().zip(counts) {
            // Act
            let requests = requests_after(input, setting, expected);

            // Assert
            assert_eq!(requests, Ok(expected), "{input:?} with {:?} off", setting.map(|setting| setting.name));
        }
    }
}

/// Covers FORMAT-010: the settings hold for a document that is already open, and as soon as they are switched on again.
#[test]
fn choose_when_a_setting_is_switched_on_again_should_format_in_the_open_document() {
    // Arrange
    let opened = DiagnosticsShell::open("\n").expect("the file opens");
    opened.choose(&ON_SEMICOLON, false);
    opened.replace(&(0..0), ";");
    opened.shell.settle();
    let while_off = opened.host.received("formatRequest").len();

    // Act
    opened.choose(&ON_SEMICOLON, true);
    opened.replace(&(1..1), ";");
    opened.shell.wait_until(|_| !opened.host.received("formatRequest").is_empty());
    opened.shell.settle();

    // Assert
    assert_eq!((while_off, opened.host.received("formatRequest").len()), (0, 1));
}

/// Covers FORMAT-018 and OPTCSHARP-006: the page holds the five settings under one heading, each on by default and open to agents. Those for `;` and `}` can be
/// changed only while the one for typing is on.
#[test]
fn options_page_when_opened_should_show_the_settings_of_formatting() {
    // Arrange
    let shell = CSharpShell::new(ScriptedHost::default().connector(), no_host(), &[]).expect("the shell can be set up");
    shell.context.update(|app| {
        for (id, name, parent) in [
            ("text-editor", "Text Editor", None),
            ("text-editor.c-sharp", "C#", Some("text-editor")),
            ("text-editor.c-sharp.code-style", "Code Style", Some("text-editor.c-sharp")),
            ("text-editor.c-sharp.code-style.formatting", "Formatting", Some("text-editor.c-sharp.code-style")),
        ] {
            let entry = OptionsEntry { id, name, parent, place: parent.map(|_| GroupPlace::new(10)), search_words: &[] };
            register_options_entry(app, entry).expect("the option entry is new");
        }
    });
    let page = CommandArguments::default().with("page", "text-editor.c-sharp.code-style.formatting.general");

    // Act
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &page, app));
    let items = || {
        let window = shell.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
        let groups = window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
        let group = groups.into_iter().find(|group| group.get("heading") == Some(&json!("General"))).unwrap_or_default();
        group.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let shown = items();
    let change = CommandArguments::default().with("setting", WHEN_TYPING.name).with("value", "false");
    let changed = shell.context.update(|app| CommandDispatcher::run(CommandId::new("options.set-value"), &change, app));
    let enabled_while_off: Vec<Value> = items().iter().map(|item| item.get("isEnabled").cloned().unwrap_or_default()).collect();

    // Assert
    assert_eq!((outcome, changed), (CommandOutcome::Completed, CommandOutcome::Completed));
    let shown: Vec<[Value; 5]> = shown
        .iter()
        .map(|item| ["setting", "label", "value", "isImplemented", "isEnabled"].map(|field| item.get(field).cloned().unwrap_or_default()))
        .collect();
    assert_eq!(shown, SETTINGS.map(|(setting, label)| [json!(setting.name), json!(label), json!(true), json!(true), json!(true)]));
    assert_eq!(enabled_while_off, [true, false, false, true, true].map(Value::from));
    let settings = shell.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    for (setting, _) in SETTINGS {
        let listed = settings.as_array().and_then(|all| all.iter().find(|listed| listed.get("name") == Some(&json!(setting.name)))).cloned();
        assert_eq!(listed.unwrap_or_default().get("isForUserOnly"), Some(&json!(false)), "agents may change {}", setting.name);
    }
}
