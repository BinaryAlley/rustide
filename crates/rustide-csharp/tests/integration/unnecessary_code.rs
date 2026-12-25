//! Behavior tests for unnecessary code that is faded (SYNTAX-085 to SYNTAX-092 in specs/editor/syntax-coloring.md), from the command that opens a file to what
//! the state of the document tells agents, with a language host that the test plays.

use std::ops::Range;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    scripted_host::ScriptedHost,
};

/// A C# file with a piece of every kind.
const USE: &str = "// Use\nusing System.Text;\n\nclass Use\n{\n    long count;\n    long Read(int value)\n    {\n        return (int)value + this.count;\n        return (long)2;\n    }\n}\n";

/// The unnecessary pieces of [`USE`]: each as it is written, which is nowhere else in the file, and its kind.
const PIECES: [(&str, &str); 5] = [
    ("using System.Text;", "unusedUsing"),
    ("(int)", "redundantCast"),
    ("this", "unneededThis"),
    ("return (long)2;", "unreachableStatement"),
    ("(long)", "redundantCast"),
];

/// The setting for unused `using` directives.
const FADE_USINGS: Setting<bool> = Setting { name: "csharp.fade-out-unused-usings", default: true, description: "" };

/// The setting for statements that can never run.
const FADE_UNREACHABLE: Setting<bool> = Setting { name: "csharp.fade-out-unreachable-code", default: true, description: "" };

/// Returns the bytes of `text` that hold `piece`.
#[expect(clippy::expect_used, reason = "the tests look only for pieces that they wrote into the text")]
fn place_of(text: &str, piece: &str) -> Range<usize> {
    let start = text.find(piece).expect("the text holds the piece");
    start..start + piece.len()
}

/// Returns the answer of a language host that found `pieces` in `text`, in UTF-16 code units.
#[expect(clippy::expect_used, reason = "a piece that was found starts at a character")]
fn outcome_of(text: &str, pieces: &[(&str, &str)]) -> Value {
    let units = |part: &str| part.encode_utf16().count();
    let ranges: Vec<Value> = pieces
        .iter()
        .map(|&(piece, kind)| {
            let before = text.get(..place_of(text, piece).start).expect("a piece starts at a character");
            json!({ "start": units(before), "length": units(piece), "kind": kind })
        })
        .collect();
    json!({ "kind": "completed", "ranges": ranges })
}

/// Returns what the state of a document with the text `text` says when `pieces` are faded, in bytes.
fn faded_of(text: &str, pieces: &[(&str, &str)]) -> Value {
    pieces
        .iter()
        .map(|&(piece, kind)| {
            let place = place_of(text, piece);
            json!({ "start": place.start, "end": place.end, "kind": kind })
        })
        .collect()
}

/// The application with a C# file open, and the language host that the test plays.
struct FadingShell {
    /// The application.
    shell: CSharpShell,
    /// The language host.
    host: ScriptedHost,
}

impl FadingShell {
    /// Opens a file with the text `text`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request for unnecessary code is told at once, because no test needs to wait for one then.
    fn open(text: &str) -> Result<Self, String> {
        Self::open_colored(text, json!([]))
    }

    /// Opens a file with the text `text`, which the language host colors with `colors`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work, as [`FadingShell::open`] does.
    fn open_colored(text: &str, colors: Value) -> Result<Self, String> {
        if !ScriptedHost::is_unnecessary_code_known() {
            return Err("the protocol has no request for unnecessary code".to_owned());
        }
        let host = ScriptedHost::default();
        host.color(colors);
        let shell = CSharpShell::new(host.connector(), no_host(), &[("Use.cs", text), ("Other.cs", "class Other;\n")])?;
        let outcome = shell.open_file("Use.cs");
        if outcome == CommandOutcome::Completed { Ok(Self { shell, host }) } else { Err(format!("the file did not open: {outcome:?}")) }
    }

    /// Opens a file with the text `text`, and fades `pieces` of it.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn open_faded(text: &str, pieces: &[(&str, &str)]) -> Result<Self, String> {
        let fading = Self::open(text)?;
        let request = fading.request(1)?;
        fading.answer(&request, &outcome_of(text, pieces))?;
        fading.wait_for(&faded_of(text, pieces))?;
        Ok(fading)
    }

    /// Returns the bodies of all requests for unnecessary code so far.
    fn requests(&self) -> Vec<Value> {
        self.host.received("unnecessaryCodeRequest")
    }

    /// Waits for the request with the 1-based `number`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    fn request(&self, number: usize) -> Result<Value, String> {
        self.shell.wait_until(|_| self.requests().len() >= number);
        self.requests().get(number - 1).cloned().ok_or_else(|| format!("request {number} for unnecessary code did not come"))
    }

    /// Waits for a request for a newer version of the text than that of `request`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    fn newer_request(&self, request: &Value) -> Result<Value, String> {
        let version_of = |body: &Value| body.get("version").and_then(Value::as_u64);
        let newer = || self.requests().into_iter().rfind(|other| version_of(other) > version_of(request));
        self.shell.wait_until(|_| newer().is_some());
        newer().ok_or_else(|| "no request for the new text came".to_owned())
    }

    /// Answers `request` with `outcome`.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    fn answer(&self, request: &Value, outcome: &Value) -> Result<(), String> {
        self.host.answer(request, outcome).map_err(|error| error.to_string())
    }

    /// Returns what the state of the document says is faded.
    fn faded(&self) -> Value {
        self.shell.active_state("fadedCode")
    }

    /// Waits until the state says that `expected` is faded.
    ///
    /// # Errors
    ///
    /// Returns what it says instead.
    fn wait_for(&self, expected: &Value) -> Result<(), String> {
        if self.shell.wait_until(|_| self.faded() == *expected) { Ok(()) } else { Err(format!("faded is {}, not {expected}", self.faded())) }
    }

    /// Runs the command `id` with `arguments`, as a person does.
    fn run_with(&self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.shell.context.run_until_parked();
        outcome
    }

    /// Types `text` in the place of the bytes `place`.
    fn replace(&self, place: Range<usize>, text: &str) {
        self.run_with("editor.set-selection", &[("anchor", &place.start.to_string()), ("head", &place.end.to_string())]);
        self.run_with("editor.insert-text", &[("text", text)]);
    }

    /// Switches `setting`.
    fn choose(&self, setting: &Setting<bool>, is_on: bool) {
        self.shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));
        self.shell.context.run_until_parked();
    }

    /// Returns whether a name of the document has the color of a class.
    fn has_class_color(&self) -> bool {
        self.shell.active_state("classifiedLines").to_string().contains("type.class")
    }
}

/// Covers SYNTAX-085, SYNTAX-087, SYNTAX-090 and SYNTAX-092: an opened document is asked about once, in its version, and agents read which text is faded and
/// why.
#[test]
fn open_file_when_code_is_unnecessary_should_fade_it() {
    // Act
    let fading = FadingShell::open(USE).expect("the file opens");

    // Assert
    let request = fading.request(1).expect("the document is asked about");
    let opened = fading.host.received("documentOpenedNotification");
    let place = |body: &Value| (body.get("path").cloned(), body.get("version").cloned());
    assert_eq!(opened.iter().map(place).collect::<Vec<_>>(), [place(&request)], "the request does not name the opened document and its version");
    assert!([Value::Null, json!([])].contains(&fading.faded()), "nothing is faded before the answer: {}", fading.faded());
    fading.answer(&request, &outcome_of(USE, &PIECES)).expect("the application reads");
    fading.wait_for(&faded_of(USE, &PIECES)).expect("the pieces are faded");
    fading.shell.settle();
    assert_eq!(fading.requests().len(), 1, "an answered document is not asked about again");
}

/// Covers SYNTAX-090 and SYNTAX-092: the places of the language host count UTF-16 code units, those of the state bytes.
#[test]
fn open_file_when_characters_of_several_bytes_come_first_should_fade_the_right_text() {
    // Arrange
    let text = USE.replace("// Use", "// é𝄞\u{301} 中");

    // Act
    let fading = FadingShell::open_faded(&text, &PIECES);

    // Assert
    assert_eq!(fading.err(), None);
}

/// Covers SYNTAX-088: an edit removes the fading of what it touches in the same frame, without an answer, and the rest moves with its text.
#[test]
fn insert_text_when_code_is_faded_should_remove_the_touched_pieces_and_move_the_others() {
    // Arrange
    let [using, cast, this, statement, inner_cast] = PIECES;
    let place = |piece: &str| place_of(USE, piece);
    let at = |offset: usize| offset..offset;
    let cases = [
        ("above all of them", at(3), PIECES.to_vec()),
        ("between two of them", at(place("class Use").end), PIECES.to_vec()),
        ("inside a using", at(place(using.0).start + 8), vec![cast, this, statement, inner_cast]),
        ("directly before a using", at(place(using.0).start), vec![cast, this, statement, inner_cast]),
        ("directly behind a using", at(place(using.0).end), vec![cast, this, statement, inner_cast]),
        ("inside a cast", at(place(cast.0).start + 1), vec![using, this, statement, inner_cast]),
        ("over a whole this", place(this.0), vec![using, cast, statement, inner_cast]),
        ("in a statement, away from its cast", at(place(statement.0).end - 1), vec![using, cast, this, inner_cast]),
        ("in a cast inside a statement", at(place(inner_cast.0).start + 1), vec![using, cast, this]),
        ("from one piece into another", place(cast.0).start + 2..place(this.0).start + 1, vec![using, statement, inner_cast]),
    ];

    for (case, edited, expected) in cases {
        let fading = FadingShell::open_faded(USE, &PIECES).unwrap_or_else(|error| panic!("case: {case}: {error}"));
        let mut text = USE.to_owned();
        text.replace_range(edited.clone(), "1");

        // Act
        fading.replace(edited, "1");

        // Assert
        assert_eq!(fading.faded(), faded_of(&text, &expected), "case: {case}");
        fading.shell.settle();
        assert_eq!(fading.faded(), faded_of(&text, &expected), "case: {case}: the fading changed without an answer");
    }
}

/// Covers SYNTAX-087 and SYNTAX-088: an edit cancels the request for the text before it, and the new text is asked about. An answer that comes all the same is
/// moved forward or dropped, and never takes the place of the answer for the newer text.
#[test]
fn insert_text_when_a_request_waits_should_cancel_it_and_ask_for_the_new_text() {
    // Arrange
    let fading = FadingShell::open(USE).expect("the file opens");
    let old_request = fading.request(1).expect("the document is asked about");
    let text = format!("1{USE}");

    // Act
    fading.replace(0..0, "1");

    // Assert
    let new_request = fading.newer_request(&old_request).expect("the new text is asked about");
    assert!(fading.shell.wait_until(|_| fading.host.is_cancelled(&old_request)), "the request for the old text was not cancelled");

    fading.answer(&old_request, &outcome_of(USE, &PIECES)).expect("the application reads");
    fading.shell.settle();
    let after_old_answer = fading.faded();
    assert!([Value::Null, json!([]), faded_of(&text, &PIECES)].contains(&after_old_answer), "an old answer was shown at old places: {after_old_answer}");
    let found = PIECES.get(1..3).expect("there are more pieces");
    fading.answer(&new_request, &outcome_of(&text, found)).expect("the application reads");
    fading.wait_for(&faded_of(&text, found)).expect("the new answer replaces all fading");
    fading.answer(&old_request, &outcome_of(USE, &PIECES)).expect("the application reads");
    fading.shell.settle();
    assert_eq!(fading.faded(), faded_of(&text, found), "an old answer took the place of a newer one");
}

/// Covers SYNTAX-087: a closed document needs no answer.
#[test]
fn close_document_when_a_request_waits_should_cancel_it() {
    // Arrange
    let fading = FadingShell::open(USE).expect("the file opens");
    let request = fading.request(1).expect("the document is asked about");

    // Act
    let outcome = fading.shell.run("window.close-document");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(fading.shell.wait_until(|_| fading.host.is_cancelled(&request)), "the request was not cancelled");
}

/// Covers SYNTAX-087: when the language host knows something else, the same text is asked about again, and the old fading stays until the answer.
#[test]
fn knowledge_changed_when_code_is_faded_should_ask_again_and_keep_the_fading_until_the_answer() {
    // Arrange
    let fading = FadingShell::open_faded(USE, &PIECES).expect("the pieces are faded");
    let first = fading.request(1).expect("the document was asked about");

    // Act
    fading.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");

    // Assert
    let second = fading.request(2).expect("the document is asked about again");
    assert_eq!(second.get("version"), first.get("version"));
    fading.shell.settle();
    assert_eq!(fading.faded(), faded_of(USE, &PIECES), "the old fading did not stay");
    let found = PIECES.get(..1).expect("there are more pieces");
    fading.answer(&second, &outcome_of(USE, found)).expect("the application reads");
    fading.wait_for(&faded_of(USE, found)).expect("the new answer replaces all fading");
}

/// Covers SYNTAX-083 and SYNTAX-087: a request that fails is repeated, three failures in a row are the last, and the colors stay as they are.
#[test]
fn open_file_when_every_request_fails_should_ask_three_times_and_keep_the_colors() {
    // Arrange
    let colors = json!([{ "start": 6, "length": 3, "classification": "type.class" }]);
    let fading = FadingShell::open_colored("class Use;\n", colors).expect("the file opens");
    assert!(fading.shell.wait_until(|_| fading.has_class_color()), "the file has no colors");
    let failed = json!({ "kind": "failed", "message": "no analysis" });

    // Act
    for number in 1..=3 {
        let request = fading.request(number).expect("the failed request is repeated");
        fading.answer(&request, &failed).expect("the application reads");
    }

    // Assert
    for _ in 0..5 {
        fading.shell.settle();
    }
    assert_eq!(fading.requests().len(), 3, "a host that always fails is asked on and on");
    assert!(fading.has_class_color(), "a failure took the colors away");
}

/// Covers SYNTAX-089: every piece came with its kind, so a setting takes effect at once and without a new request. Casts and `this` have no setting, and a cast
/// inside a statement is a piece of its own.
#[test]
fn set_when_a_setting_of_fading_changes_should_fade_by_kind_without_a_new_request() {
    // Arrange
    let [using, cast, this, statement, inner_cast] = PIECES;
    let fading = FadingShell::open_faded(USE, &PIECES).expect("the pieces are faded");
    let steps = [
        (FADE_USINGS, false, vec![cast, this, statement, inner_cast]),
        (FADE_UNREACHABLE, false, vec![cast, this, inner_cast]),
        (FADE_USINGS, true, vec![using, cast, this, inner_cast]),
        (FADE_UNREACHABLE, true, PIECES.to_vec()),
    ];

    for (setting, is_on, expected) in steps {
        // Act
        fading.choose(&setting, is_on);

        // Assert
        assert_eq!(fading.faded(), faded_of(USE, &expected), "{} is {is_on}", setting.name);
    }
    fading.shell.settle();
    assert_eq!(fading.requests().len(), 1, "a changed setting needs no new answer");
}

/// Covers SYNTAX-088 and SYNTAX-089: what a setting hides still moves with its text, so that it is at the right place when it is shown again.
#[test]
fn set_when_the_text_changed_while_the_setting_was_off_should_fade_the_moved_piece() {
    // Arrange
    let fading = FadingShell::open_faded(USE, &PIECES).expect("the pieces are faded");
    fading.choose(&FADE_USINGS, false);
    fading.replace(0..0, "1");

    // Act
    fading.choose(&FADE_USINGS, true);

    // Assert
    assert_eq!(fading.faded(), faded_of(&format!("1{USE}"), &PIECES));
}

/// Covers SYNTAX-087: a language host that is slow with the unnecessary code holds up neither the colors nor the typing.
#[test]
fn open_file_when_the_answer_does_not_come_should_color_and_edit_as_usual() {
    // Arrange
    let fading = FadingShell::open("class Use;\n").expect("the file opens");
    fading.request(1).expect("the document is asked about");
    fading.host.color(json!([{ "start": 6, "length": 4, "classification": "type.class" }]));

    // Act
    fading.replace(9..9, "1");

    // Assert
    assert!(fading.shell.wait_until(|_| fading.has_class_color()), "the edited text has no colors");
    assert!([Value::Null, json!([])].contains(&fading.faded()), "{}", fading.faded());
}

/// Covers SYNTAX-087: when the language host ends, the fading that is there stays with its text, editing goes on, and the next host is asked.
#[test]
fn insert_text_when_the_host_has_ended_should_go_on_and_ask_the_next_host() {
    // Arrange
    let fading = FadingShell::open_faded(USE, &PIECES).expect("the pieces are faded");
    let first = fading.request(1).expect("the document was asked about");
    fading.host.stop();
    fading.shell.settle();
    let text = format!("1{USE}");

    // Act
    fading.replace(0..0, "1");

    // Assert
    assert_eq!(fading.faded(), faded_of(&text, &PIECES));
    let request = fading.newer_request(&first).expect("the next host is asked");
    let found = PIECES.get(..2).expect("there are more pieces");
    fading.answer(&request, &outcome_of(&text, found)).expect("the application reads");
    fading.wait_for(&faded_of(&text, found)).expect("the next host's answer is shown");
}

/// Covers SYNTAX-092: an answer that breaks the rules of the protocol fades nothing outside the text and nothing that cuts a character, and the next right
/// answer is shown as usual.
#[test]
fn answer_when_places_do_not_fit_the_text_should_fade_only_whole_characters_of_it() {
    // Arrange
    let text = "// é𝄞\nusing System.Text;\n";
    let range = |start: u32, length: u32| json!({ "start": start, "length": length, "kind": "unusedUsing" });
    let many: Vec<Value> = (0..20_000).map(|_| range(0, 1)).collect();
    let cases = [
        ("past the end of the text", json!([range(7, 4_000)])),
        ("at the largest place", json!([range(u32::MAX, u32::MAX)])),
        ("nothing at all", json!([range(7, 0)])),
        ("from inside a character", json!([range(5, 3)])),
        ("into a character", json!([range(0, 5)])),
        ("out of order", json!([range(10, 3), range(0, 2)])),
        ("overlapping in part", json!([range(0, 9), range(7, 9)])),
        ("the same 20,000 times", Value::Array(many)),
    ];

    for (case, ranges) in cases {
        let fading = FadingShell::open(text).unwrap_or_else(|error| panic!("case: {case}: {error}"));
        let request = fading.request(1).unwrap_or_else(|error| panic!("case: {case}: {error}"));

        // Act
        fading.answer(&request, &json!({ "kind": "completed", "ranges": ranges })).expect("the application reads");

        // Assert
        fading.shell.settle();
        for piece in fading.faded().as_array().into_iter().flatten() {
            let place = |name: &str| piece.get(name).and_then(Value::as_u64).and_then(|place| usize::try_from(place).ok());
            let faded = place("start").zip(place("end")).and_then(|(start, end)| text.get(start..end));
            assert!(faded.is_some_and(|faded| !faded.is_empty()), "case: {case}: {piece} is not a piece of the text");
        }
        fading.replace(text.len()..text.len(), "1");
        let request = fading.newer_request(&request).unwrap_or_else(|error| panic!("case: {case}: {error}"));
        let edited = format!("{text}1");
        let found = PIECES.get(..1).expect("there are more pieces");
        fading.answer(&request, &outcome_of(&edited, found)).expect("the application reads");
        fading.wait_for(&faded_of(&edited, found)).unwrap_or_else(|error| panic!("case: {case}: {error}"));
    }
}
