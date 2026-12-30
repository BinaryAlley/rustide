//! Behavior tests for the brackets of C# code (specs/editor/brackets.md): which characters count is decided by the coloring of C#, so these tests open C# files
//! and read what the state of the document tells agents. None needs the language host.

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    scripted_host::ScriptedHost,
};

/// Opens a C# file with `text`, and waits until it has its colors.
///
/// # Errors
///
/// Returns why that did not work.
pub(crate) fn open(text: &str) -> Result<CSharpShell, String> {
    let host = ScriptedHost::default();
    host.color(json!([]));
    let shell = CSharpShell::new(host.connector(), no_host(), &[("Use.cs", text)])?;
    let outcome = shell.open_file("Use.cs");
    if outcome != CommandOutcome::Completed {
        return Err(format!("the file did not open: {outcome:?}"));
    }
    let is_colored = shell.wait_until(|waiting| waiting.active_state("classifiedLines").to_string().contains("keyword"));
    if is_colored { Ok(shell) } else { Err("the file got no colors".to_owned()) }
}

/// Returns the text of `text` from the first marked bracket to the last one, with the caret at the byte `caret`; `None` when nothing is marked.
fn marked_part(shell: &CSharpShell, text: &str, caret: usize) -> Option<String> {
    let caret = caret.to_string();
    let arguments = CommandArguments::default().with("anchor", caret.as_str()).with("head", caret.as_str());
    shell.context.update(|app| CommandDispatcher::run(CommandId::new("editor.set-selection"), &arguments, app));
    shell.context.run_until_parked();
    let state = shell.active_state("matchingBrackets");
    let offset = |pointer: &str| state.pointer(pointer).and_then(Value::as_u64).and_then(|offset| usize::try_from(offset).ok());
    let (start, end) = (offset("/0/start")?, offset("/1/end")?);
    text.get(start..end).map(str::to_owned)
}

/// Covers BRACKET-001, BRACKET-002 and BRACKET-010: `|` is where the caret stands.
#[test]
fn set_selection_when_the_caret_is_at_a_bracket_of_csharp_should_mark_what_belongs_together() {
    // Arrange
    let cases = [
        ("a method's parameters", "class A { void B|(int c) { } }", Some("(int c)")),
        ("a block", "class A |{ void B() { } }", Some("{ void B() { } }")),
        ("an indexer", "class A { int B(int[] c) => c[0]|; }", Some("[0]")),
        ("type arguments", "class A { List<Dictionary<int, B>>| c; }", Some("<Dictionary<int, B>>")),
        ("inner type arguments", "class A { List<Dictionary|<int, B>> c; }", Some("<int, B>")),
        ("an operator", "class A { bool B(int c) => c |< 1 && c > 0; }", None),
        ("in a string", "class A { string b = \"|(c)\"; }", None),
        ("in a comment", "class A { /* |(c) */ }", None),
        ("in documentation", "/// |(c)\nclass A { }", None),
        ("a character literal", "class A { char b = '|('; char c = ')'; }", None),
        ("around a character literal", "class A { int b = |(')'); }", Some("(')')")),
        ("in code that is switched off", "#if NEVER\nclass B |{ }\n#endif\nclass A { }", None),
        ("behind the brace of a hole", "class A { string b = $\"({|c(1)})\"; }", None),
        ("a call in a hole", "class A { string b = $\"({c|(1)})\"; }", Some("(1)")),
        ("a hole from before", "class A { string b = $\"(|{c(1)})\"; }", Some("{c(1)}")),
        ("text around a hole", "class A { string b = $\"|({c(1)})\"; }", None),
        ("an escaped brace", "class A { string b = $\"|{{c}}\"; }", None),
    ];

    for (case, marked_text, expected) in cases {
        let caret = marked_text.find('|').expect("the caret is given");
        let text = marked_text.replacen('|', "", 1);
        let shell = open(&text).unwrap_or_else(|error| panic!("case: {case}: {error}"));

        // Act
        let marked = marked_part(&shell, &text, caret);

        // Assert
        assert_eq!(marked.as_deref(), expected, "case: {case}");
    }
}
