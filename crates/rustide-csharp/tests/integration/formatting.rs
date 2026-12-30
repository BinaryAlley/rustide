//! Behavior tests for what the application asks the language host when it formats code, and which answers it takes (FORMAT-019 to FORMAT-023 in
//! specs/editor/formatting.md), from the commands to the text, with a language host that the test plays.

use std::ops::Range;

use gpui::ClipboardItem;
use rustide_user_interface::{StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    diagnostics_shell::{DiagnosticsShell, place_of},
    scripted_host::ScriptedHost,
};

/// A C# file with three statements that are not in style, behind characters of several bytes and units.
const USE: &str = "class Use\n{\n    // é𝄞\n    int  first=1;\n    int  second=2;\n    int  third=3;\n}\n";

/// An edit of an answer: the bytes of the text that it replaces, and the new text.
pub(crate) type Edit = (Range<usize>, &'static str);

/// Returns how many UTF-16 code units the first `length` bytes of `text` have.
#[expect(clippy::expect_used, reason = "the tests name only places at whole characters of the text")]
pub(crate) fn units(text: &str, length: usize) -> usize {
    text.get(..length).expect("a place is at a whole character").encode_utf16().count()
}

/// Returns `edit` of `text` as it is on the wire.
pub(crate) fn wire_edit(text: &str, (place, new): &Edit) -> Value {
    json!({ "start": units(text, place.start), "end": units(text, place.end), "text": new })
}

/// Returns the answer of a language host that formats `text` with `edits`.
fn formatted(text: &str, edits: &[Edit]) -> Value {
    json!({ "kind": "formatted", "edits": edits.iter().map(|edit| wire_edit(text, edit)).collect::<Vec<_>>() })
}

/// Returns the edits that put the statement `int  <name>=<digit>;` of `text` in style.
fn edits_of(text: &str, name: &str) -> [Edit; 3] {
    let place = place_of(text, &format!("int  {name}="));
    [(place.start + 3..place.start + 5, " "), (place.end - 1..place.end - 1, " "), (place.end..place.end, " ")]
}

/// The application with the file `Use.cs` open, and the language host that the test plays.
struct FormattingShell {
    /// The application and the host.
    opened: DiagnosticsShell,
}

impl FormattingShell {
    /// Opens a file with the text `text`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request to format is told at once, because no test needs to wait for one then.
    fn open(text: &str) -> Result<Self, String> {
        if !ScriptedHost::is_format_request_known() {
            return Err("the protocol has no request to format".to_owned());
        }
        Ok(Self { opened: DiagnosticsShell::open(text)? })
    }

    /// Opens [`USE`] without the semicolon behind `first`, and types it. Returns the text with it, and the request for it.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn open_and_type_semicolon() -> Result<(Self, Value), String> {
        let before = USE.replace("first=1;", "first=1");
        let shell = Self::open(&before)?;
        let end = place_of(&before, "first=1").end;
        shell.opened.replace(&(end..end), ";");
        let request = shell.request(1)?;
        Ok((shell, request))
    }

    /// Returns the bodies of all requests to format so far.
    fn requests(&self) -> Vec<Value> {
        self.opened.host.received("formatRequest")
    }

    /// Waits for the request with the 1-based `number`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    fn request(&self, number: usize) -> Result<Value, String> {
        self.opened.shell.wait_until(|_| self.requests().len() >= number);
        self.requests().get(number - 1).cloned().ok_or_else(|| format!("request {number} to format did not come"))
    }

    /// Runs the command `id`, and returns the request with the 1-based `number` that it makes.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    fn ask(&self, id: &'static str, number: usize) -> Result<Value, String> {
        self.opened.shell.run(id);
        self.request(number)
    }

    /// Answers `request` with `outcome`.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    fn answer(&self, request: &Value, outcome: &Value) -> Result<(), String> {
        self.opened.host.respond("formatResponse", request, outcome).map_err(|error| error.to_string())
    }

    /// Answers `request` with `outcome`, and returns the text after everything that comes of it.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    fn text_after(&self, request: &Value, outcome: &Value) -> Result<String, String> {
        self.answer(request, outcome)?;
        self.opened.shell.settle();
        Ok(self.text())
    }

    /// Waits until the text is `expected`.
    ///
    /// # Errors
    ///
    /// Returns what it is instead.
    fn wait_for_text(&self, expected: &str) -> Result<(), String> {
        if self.opened.shell.wait_until(|_| self.text() == expected) { Ok(()) } else { Err(format!("the text is {:?}, not {expected:?}", self.text())) }
    }

    /// Returns the text of the document.
    fn text(&self) -> String {
        self.opened.shell.active_state("text").as_str().unwrap_or_default().to_owned()
    }

    /// Returns where the caret is, in UTF-16 code units.
    fn caret(&self) -> Option<usize> {
        let head = self.opened.shell.active_state("selection").get("head").and_then(Value::as_u64)?;
        Some(units(&self.text(), usize::try_from(head).ok()?))
    }

    /// Returns whether the document counts as changed, and the steps that can be undone.
    fn changes(&self) -> (Value, Value) {
        let steps = self.opened.shell.context.read(|app| StateRegistry::read(app, "shell.undo-steps")).unwrap_or_default();
        (self.opened.shell.active_state("isModified"), steps)
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.opened.shell.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
    }

    /// Returns the version of the text that the language host was told last.
    fn told_version(&self) -> Option<Value> {
        let told = self.opened.host.received("documentChangedNotification").pop().or_else(|| self.opened.host.received("documentOpenedNotification").pop());
        told?.get("version").cloned()
    }
}

/// Covers FORMAT-019: the command names the open document, its version, the whole text, and the style that the editor uses for the file.
#[test]
fn format_document_when_run_should_ask_with_the_style_of_the_file() {
    // Arrange
    let spaces = "class Use\n{\n    int  first=1;\n}\n";
    let cases = [
        ("spaces and line feeds", spaces.to_owned(), false, "\n"),
        ("carriage returns and line feeds", spaces.replace('\n', "\r\n"), false, "\r\n"),
        ("carriage returns", spaces.replace('\n', "\r"), false, "\r"),
        ("tabs", spaces.replace("    ", "\t"), true, "\n"),
    ];

    for (case, text, uses_tabs, line_ending) in cases {
        let shell = FormattingShell::open(&text).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        let request = shell.ask("edit.format-document", 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Assert
        let opened = shell.opened.host.received("documentOpenedNotification").pop().expect("the document was opened");
        let expected = json!({
            "requestId": request.get("requestId"),
            "path": opened.get("path"),
            "version": opened.get("version"),
            "scope": { "kind": "document" },
            "style": { "indentSize": 4, "tabSize": 4, "usesTabs": uses_tabs, "lineEnding": line_ending },
        });
        assert_eq!(request, expected, "case: {case}");
    }
}

/// Covers FORMAT-019: a selection is sent in UTF-16 code units, in the order of the text whichever end the caret is at.
#[test]
fn format_selection_when_text_is_selected_should_ask_with_its_place() {
    // Arrange
    let place = place_of(USE, "int  second=2;");
    let expected = json!({ "kind": "range", "start": units(USE, place.start), "end": units(USE, place.end) });

    for (anchor, head) in [(place.start, place.end), (place.end, place.start)] {
        let shell = FormattingShell::open(USE).expect("the file opens");
        shell.opened.run_with("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);

        // Act
        let request = shell.ask("edit.format-selection", 1).expect("the selection is asked about");

        // Assert
        assert_eq!(request.get("scope"), Some(&expected), "from {anchor} to {head}");
    }
}

/// Covers FORMAT-004 and FORMAT-019: with nothing selected the line of the caret is sent. Whether its line break belongs to it is left open.
#[test]
fn format_selection_when_nothing_is_selected_should_ask_with_the_line_of_the_caret() {
    // Arrange
    let line = place_of(USE, "    int  second=2;");
    let shell = FormattingShell::open(USE).expect("the file opens");
    shell.opened.select(&(line.start + 7..line.start + 7));

    // Act
    let request = shell.ask("edit.format-selection", 1).expect("the line is asked about");

    // Assert
    let scope = request.get("scope").cloned().unwrap_or_default();
    let of_line = |end: usize| json!({ "kind": "range", "start": units(USE, line.start), "end": units(USE, end) });
    assert!([of_line(line.end), of_line(line.end + 1)].contains(&scope), "the scope is {scope}");
}

/// Covers FORMAT-020 and FORMAT-022: the edits of an answer are in the offsets of the version it is for, and are put into the text together, as one step.
#[test]
fn answer_when_only_white_space_changes_should_change_the_text_in_one_step() {
    // Arrange
    let of_all = ["first", "second", "third"].map(|name| edits_of(USE, name)).concat();
    let gap = place_of(USE, "  first");
    let code = place_of(USE, "int  first=1;");
    let brace = place_of(USE, "\n{");
    let cases = [
        ("several", of_all, USE.replace("int  ", "int ").replace('=', " = ")),
        ("around code that stays", vec![(code, "int first = 1;")], USE.replace("int  first=1;", "int first = 1;")),
        ("side by side", vec![(gap.start..gap.start + 1, ""), (gap.start + 1..gap.start + 2, "\t")], USE.replace("  first", "\tfirst")),
        ("of line breaks", vec![(brace.start..brace.start + 1, "\n    \n")], USE.replace("Use\n{", "Use\n    \n{")),
    ];

    for (case, edits, expected) in cases {
        let shell = FormattingShell::open(USE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.ask("edit.format-document", 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.answer(&request, &formatted(USE, &edits)).expect("the application reads");

        // Assert
        shell.wait_for_text(&expected).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.opened.shell.run("edit.undo");
        assert_eq!(shell.text(), USE, "case: {case}: one undo did not take back the whole answer");
    }
}

/// Covers FORMAT-020: answers without edits, and without a result, change nothing, and a failure is told in the words of the language host.
#[test]
fn answer_when_there_is_nothing_to_apply_should_leave_the_document_unchanged() {
    // Arrange
    let cases = [
        ("no edits", json!({ "kind": "formatted", "edits": [] }), ""),
        ("cancelled", json!({ "kind": "cancelled" }), ""),
        ("failed", json!({ "kind": "failed", "message": "no formatter today" }), "no formatter today"),
    ];

    for (case, outcome, told) in cases {
        let shell = FormattingShell::open(USE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = shell.changes();
        let request = shell.ask("edit.format-document", 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        let text = shell.text_after(&request, &outcome).expect("the application reads");

        // Assert
        assert_eq!((text.as_str(), shell.changes()), (USE, before), "case: {case}");
        assert!(shell.status().contains(told), "case: {case}: the status bar says {:?}", shell.status());
    }
}

/// Returns answers for [`USE`] that must be refused whole, each with what is wrong with it. All but one have an edit that would be right alone.
fn refused_answers() -> Vec<(&'static str, Value)> {
    let good = || wire_edit(USE, &(edits_of(USE, "first")[0].clone()));
    let code = place_of(USE, "first=1");
    let name = units(USE, code.start);
    let gap = name - 2;
    let clef = units(USE, place_of(USE, "𝄞").start) + 1;
    let length = units(USE, USE.len());
    let edit = |start: usize, end: usize, text: &str| json!({ "start": start, "end": end, "text": text });
    let cases = vec![
        ("behind the end of the text", vec![good(), edit(length + 1, length + 1, " ")]),
        ("over the end of the text", vec![good(), edit(length - 1, length + 1, "")]),
        ("at the largest place", vec![good(), json!({ "start": u32::MAX, "end": u32::MAX, "text": "" })]),
        ("an end before the start", vec![good(), edit(name + 6, name + 5, " ")]),
        ("overlapping", vec![good(), edit(gap + 1, gap + 2, " ")]),
        ("out of order", vec![wire_edit(USE, &(edits_of(USE, "second")[0].clone())), good()]),
        ("inside a character", vec![edit(clef, clef, " "), good()]),
        ("from inside a character", vec![edit(clef, clef + 1, ""), good()]),
        ("into a character", vec![edit(clef - 1, clef, ""), good()]),
        ("code is lost", vec![good(), edit(name, name + 1, "")]),
        ("code is added", vec![good(), edit(name, name, "x")]),
        ("code is another", vec![good(), edit(name, name + 5, "fifth")]),
        ("code is in another order", vec![good(), edit(name + 5, name + 7, "1=")]),
        ("code moves from one edit to another", vec![good(), edit(name + 5, name + 6, ""), edit(name + 7, name + 7, "=")]),
        ("a space that is no space of code", vec![good(), edit(name + 5, name + 5, "\u{a0}")]),
        ("a character without a width", vec![good(), edit(name + 5, name + 5, "\u{200b}")]),
        ("a NUL character", vec![good(), edit(name + 5, name + 5, "\0")]),
        ("the text twice", vec![edit(0, length, &USE.repeat(2))]),
    ];
    cases.into_iter().map(|(case, edits)| (case, json!({ "kind": "formatted", "edits": edits }))).collect()
}

/// Covers FORMAT-022: an answer with one wrong edit is refused whole, the status bar says it, and the next right answer is taken as usual.
#[test]
fn answer_when_an_edit_is_wrong_should_be_refused_whole() {
    // Arrange
    let expected = USE.replace("int  first=1;", "int first = 1;");

    for (case, outcome) in refused_answers() {
        let shell = FormattingShell::open(USE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = shell.changes();
        let request = shell.ask("edit.format-document", 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        let text = shell.text_after(&request, &outcome).expect("the application reads");

        // Assert
        assert_eq!((text.as_str(), shell.changes()), (USE, before), "case: {case}");
        assert!(shell.status().contains("could not be formatted"), "case: {case}: the status bar says {:?}", shell.status());
        let next = shell.ask("edit.format-document", 2).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.answer(&next, &formatted(USE, &edits_of(USE, "first"))).expect("the application reads");
        shell.wait_for_text(&expected).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers FORMAT-022: while somebody types, nothing is said about an answer that cannot be used.
#[test]
fn insert_text_when_the_answer_cannot_be_used_should_say_nothing() {
    // Arrange
    let failed = ("failed", json!({ "kind": "failed", "message": "no formatter today" }));

    for (case, outcome) in refused_answers().into_iter().chain([failed]) {
        let (shell, request) = FormattingShell::open_and_type_semicolon().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = (shell.changes(), shell.status());

        // Act
        let text = shell.text_after(&request, &outcome).expect("the application reads");

        // Assert
        assert_eq!((text.as_str(), (shell.changes(), shell.status())), (USE, before), "case: {case}");
    }
}

/// Covers FORMAT-016 and FORMAT-023: a change of the text cancels the request of a command, wherever it is, and its late answer is dropped.
#[test]
fn insert_text_when_a_command_waits_should_cancel_it_and_drop_its_answer() {
    // Arrange
    let shell = FormattingShell::open(USE).expect("the file opens");
    let request = shell.ask("edit.format-document", 1).expect("the document is asked about");

    // Act
    shell.opened.replace(&(USE.len()..USE.len()), "x");

    // Assert
    assert!(shell.opened.shell.wait_until(|_| shell.opened.host.is_cancelled(&request)), "the request was not cancelled");
    let text = shell.text_after(&request, &formatted(USE, &edits_of(USE, "first"))).expect("the application reads");
    assert_eq!(text, format!("{USE}x"), "an answer for an old text was used");
}

/// Covers FORMAT-010, FORMAT-017 and FORMAT-019: each of the four characters is asked about once, in the version of the text that has it, with the place behind
/// it, which is that of the caret, also where the editor adds a closing brace or lines of its own.
#[test]
fn insert_text_when_a_character_can_format_should_ask_about_it() {
    // Arrange
    let cases = [
        (";", "class Use\n{\n    // é𝄞\n    int  first=1¦\n}\n"),
        ("}", "class Use\n{\n    // é𝄞\n    void Read() {\n    int  first=1;\n¦"),
        ("{", "class Use\n{\n    // é𝄞\n    void Read( )¦\n}\n"),
        ("\n", "class Use\n{\n    // é𝄞\n    void Read() {¦}\n}\n"),
    ];

    for (character, marked) in cases {
        let place = marked.find('¦').expect("the case has its place");
        let shell = FormattingShell::open(&marked.replace('¦', "")).unwrap_or_else(|reason| panic!("case: {character:?}: {reason}"));
        shell.opened.select(&(place..place));

        // Act
        if character == "\n" {
            shell.opened.shell.run("editor.new-line")
        } else {
            shell.opened.run_with("editor.insert-text", &[("text", character)])
        };

        // Assert
        let request = shell.request(1).unwrap_or_else(|reason| panic!("case: {character:?}: {reason}"));
        assert_eq!(request.get("scope"), Some(&json!({ "kind": "typed", "character": character, "end": shell.caret() })), "case: {character:?}");
        assert_eq!(request.get("version").cloned(), shell.told_version(), "case: {character:?}: the request is for another version");
        shell.opened.shell.settle();
        assert_eq!(shell.requests().len(), 1, "case: {character:?}: it was asked about more than once");
    }
}

/// Covers FORMAT-010 and FORMAT-017: other characters, and a text that an agent puts in as a whole, are not asked about.
#[test]
fn insert_text_when_it_formats_nothing_should_not_ask() {
    // Arrange
    let end = place_of(USE, "int  first=1").end;

    for text in ["2", " ", ",", ")", "x;", "\n    int  other=2;\n"] {
        let shell = FormattingShell::open(USE).unwrap_or_else(|reason| panic!("case: {text:?}: {reason}"));

        // Act
        shell.opened.replace(&(end..end), text);

        // Assert
        shell.opened.shell.settle();
        assert_eq!(shell.requests(), Vec::<Value>::new(), "case: {text:?}");
    }
}

/// Covers FORMAT-010 and FORMAT-019: what was pasted is asked about with its place in the new text.
#[test]
fn paste_when_code_is_pasted_should_ask_about_its_place() {
    // Arrange
    let pasted = "int  other=4; // 𝄞\n    ";
    let place = place_of(USE, "int  second").start;
    let shell = FormattingShell::open(USE).expect("the file opens");
    shell.opened.shell.context.write_to_clipboard(ClipboardItem::new_string(pasted.to_owned()));
    shell.opened.select(&(place..place));

    // Act
    let request = shell.ask("edit.paste", 1).expect("the pasted text is asked about");

    // Assert
    let text = shell.text();
    assert_eq!(text, USE.replace("int  second", &format!("{pasted}int  second")));
    let expected = json!({ "kind": "pasted", "start": units(&text, place), "end": units(&text, place + pasted.len()) });
    assert_eq!((request.get("scope"), request.get("version").cloned()), (Some(&expected), shell.told_version()));
}

/// Covers FORMAT-014 and FORMAT-023: the answer for a typed character is used at once, or moved along with changes in other lines.
#[test]
fn insert_text_when_other_lines_change_before_the_answer_should_move_it_forward() {
    // Arrange
    let cases = [
        ("no change", None, ""),
        ("a line above", Some(place_of(USE, "class").start), "// é𝄞\n"),
        ("a character above", Some(place_of(USE, "// é").end), "𝄞"),
        ("a character below", Some(place_of(USE, "second").end), "x"),
        ("lines below", Some(USE.len()), "// more\n"),
    ];

    for (case, place, typed) in cases {
        let (shell, request) = FormattingShell::open_and_type_semicolon().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        if let Some(place) = place {
            shell.opened.replace(&(place..place), typed);
        }
        let changed = shell.text();

        // Act
        shell.answer(&request, &formatted(USE, &edits_of(USE, "first"))).expect("the application reads");

        // Assert
        shell.wait_for_text(&changed.replace("int  first=1;", "int first = 1;")).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers FORMAT-014 and FORMAT-023: when a line that the answer edits has changed, the answer is dropped.
#[test]
fn insert_text_when_the_same_line_changes_before_the_answer_should_drop_it() {
    // Arrange
    let line = place_of(USE, "    int  first=1;");
    let name = place_of(USE, "first");
    let cases = [
        ("behind the semicolon", line.end..line.end, "x"),
        ("at the beginning of the line", line.start..line.start, " "),
        ("inside the name", name.start + 2..name.start + 2, "x"),
        ("over the name", name, "x"),
        ("the whole line", line, "x"),
    ];

    for (case, place, typed) in cases {
        let (shell, request) = FormattingShell::open_and_type_semicolon().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.opened.replace(&place, typed);
        let changed = shell.text();
        assert_ne!(changed, USE, "case: {case}: the text did not change");

        // Act
        let text = shell.text_after(&request, &formatted(USE, &edits_of(USE, "first"))).expect("the application reads");

        // Assert
        assert_eq!(text, changed, "case: {case}");
    }
}

/// Covers FORMAT-023: the answer for a pasted text is moved along with changes in other lines as well, and dropped when one of its lines has changed.
#[test]
fn paste_when_the_text_changes_before_the_answer_should_move_the_answer_or_drop_it() {
    // Arrange
    let pasted = "int  other=4;\n    ";
    let start = place_of(USE, "int  second").start;
    let after = USE.replace("int  second", &format!("{pasted}int  second"));
    let edits = edits_of(&after, "other");
    let above = place_of(&after, "class").start;
    let within = place_of(&after, "other").end;

    for (case, place, is_used) in [("above", above, true), ("in the same line", within, false)] {
        let shell = FormattingShell::open(USE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.opened.shell.context.write_to_clipboard(ClipboardItem::new_string(pasted.to_owned()));
        shell.opened.select(&(start..start));
        let request = shell.ask("edit.paste", 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.opened.replace(&(place..place), "x");
        let changed = shell.text();

        // Act
        let text = shell.text_after(&request, &formatted(&after, &edits)).expect("the application reads");

        // Assert
        let expected = if is_used { changed.replace("int  other=4;", "int other = 4;") } else { changed };
        assert_eq!(text, expected, "case: {case}");
    }
}

/// Covers FORMAT-023: there is at most one request for typing under way. A new one cancels the one before, whose late answer is not used.
#[test]
fn insert_text_when_a_request_for_typing_waits_should_cancel_it_for_the_new_one() {
    // Arrange
    let (shell, first) = FormattingShell::open_and_type_semicolon().expect("the semicolon is asked about");
    let end = place_of(USE, "second=2;").end;

    // Act
    shell.opened.replace(&(end..end), ";");

    // Assert
    let text = USE.replace("second=2;", "second=2;;");
    let second = shell.request(2).expect("the second semicolon is asked about");
    assert!(shell.opened.shell.wait_until(|_| shell.opened.host.is_cancelled(&first)), "the first request was not cancelled");
    assert!(!shell.opened.host.is_cancelled(&second), "the second request was cancelled");
    assert_eq!(shell.text_after(&first, &formatted(USE, &edits_of(USE, "first"))), Ok(text.clone()), "the answer to a cancelled request was used");
    shell.answer(&second, &formatted(&text, &edits_of(&text, "second"))).expect("the application reads");
    shell.wait_for_text(&text.replace("int  second=2;", "int second = 2;")).expect("the answer to the second request is used");
}

/// Covers FORMAT-023: an answer that nobody asked for, or that comes a second time, changes nothing.
#[test]
fn answer_when_nobody_asked_to_format_should_be_ignored() {
    // Arrange
    let shell = FormattingShell::open(USE).expect("the file opens");
    let request = shell.ask("edit.format-document", 1).expect("the document is asked about");
    let outcome = formatted(USE, &edits_of(USE, "first"));

    // Act
    let before = shell.text_after(&json!({ "requestId": u64::MAX }), &outcome);

    // Assert
    assert_eq!(before.as_deref(), Ok(USE), "an answer to no request was used");
    let once = USE.replace("int  first=1;", "int first = 1;");
    assert_eq!(shell.text_after(&request, &outcome).as_ref(), Ok(&once), "the answer after it was not used");
    assert_eq!(shell.text_after(&request, &outcome).as_ref(), Ok(&once), "the second answer to a request was used");
}
