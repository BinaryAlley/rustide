//! Behavior tests for what the application does with the answers of a language host that organizes using directives, right and wrong ones (USINGS-033,
//! USINGS-034 and USINGS-040 to USINGS-043 in specs/editor/sort-usings.md), from the commands to the text, with a language host that the test plays.

use std::cell::Cell;

use rustide_commands::CommandOutcome;
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{StateRegistry, StatusMessage};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    diagnostics_shell::{DiagnosticsShell, place_of},
    formatting::{Edit, units, wire_edit},
    scripted_host::ScriptedHost,
};

/// A C# file whose directives are not in order, behind and among characters of several bytes and units.
const USE: &str = "// é𝄞\nusing B.Second; // 𝄞\nusing A.First;\n\nclass Use\n{\n    // é𝄞\n}\n";

/// The directives of [`USE`].
const DIRECTIVES: &str = "using B.Second; // 𝄞\nusing A.First;";

/// The directives of [`USE`] in order.
const IN_ORDER: &str = "using A.First;\nusing B.Second; // 𝄞";

/// The file, in the folder of [`SolutionOnDisk`].
const FILE: &str = "Shop/App/Use.cs";

/// The command that sorts.
const SORT: &str = "edit.sort-usings";

/// The command that removes and sorts.
const REMOVE_AND_SORT: &str = "edit.remove-and-sort-usings";

/// What the status bar says when an answer is refused (USINGS-043).
const REFUSED: &str = "could not be changed";

/// Returns the answer of a language host that organizes the directives with `edits`, as they are on the wire.
fn organized(edits: &[Value]) -> Value {
    json!({ "kind": "organized", "edits": edits, "removedCount": 0, "leftUndone": [] })
}

/// Returns the edit that puts the directives of `text` in order.
fn sorting_edit(text: &str) -> Value {
    let edit: Edit = (place_of(text, DIRECTIVES), IN_ORDER);
    wire_edit(text, &edit)
}

/// The application with the file `Use.cs` of a loaded project open, and the language host that the test plays.
struct UsingsShell {
    /// The application and the host.
    opened: DiagnosticsShell,
    /// How many requests to load the solution were answered.
    answered_loads: Cell<usize>,
    /// The solution; removed when the shell is dropped.
    _files: SolutionOnDisk,
}

impl UsingsShell {
    /// Opens [`USE`] in a project that is loaded.
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request is told at once, because no test needs to wait for one then.
    fn open() -> Result<Self, String> {
        let body = json!({ "requestId": 1, "path": "a.cs", "version": 1, "action": "sort", "systemFirst": true, "separateGroups": false });
        serde_json::from_value::<MessageToHost>(json!({ "type": "organizeUsingsRequest", "body": body })).map_err(|error| error.to_string())?;
        let mut files = SolutionOnDisk::new();
        let path = files.write(FILE, USE);
        files.add_project("App", &[FILE]);
        let host = ScriptedHost::default();
        let shell = CSharpShell::new(host.connector(), no_host(), &[])?;
        let load = files.load();
        shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
        shell.settle();
        let usings = Self { opened: DiagnosticsShell { shell, host }, answered_loads: Cell::new(0), _files: files };
        let outcome = usings.opened.run_with("file.open-file", &[("path", &path.to_string_lossy())]);
        if outcome != CommandOutcome::Completed {
            return Err(format!("the file did not open: {outcome:?}"));
        }
        usings.settle();
        Ok(usings)
    }

    /// Answers the requests to load the solution that have come since the last call, as a host that has loaded it.
    fn answer_loads(&self) {
        let requests = self.opened.host.received("openWorkspaceRequest");
        for request in requests.iter().skip(self.answered_loads.get()) {
            let answer = json!({ "type": "openWorkspaceResponse", "body": { "requestId": request.get("requestId"), "completion": { "kind": "completed" } } });
            // A host that has ended in between takes nothing more, and the next one is asked again.
            let _is_sent = self.opened.host.send(&answer).is_ok();
        }
        self.answered_loads.set(requests.len());
    }

    /// Lets everything that was started come to its end.
    fn settle(&self) {
        self.opened.shell.settle();
        self.answer_loads();
        self.opened.shell.settle();
    }

    /// Returns the bodies of all requests to organize directives so far.
    fn requests(&self) -> Vec<Value> {
        self.opened.host.received("organizeUsingsRequest")
    }

    /// Runs the command `id`, and returns the request with the 1-based `number` that it makes.
    ///
    /// # Errors
    ///
    /// Returns that it did not come, with the outcome of the command.
    fn ask(&self, id: &'static str, number: usize) -> Result<Value, String> {
        let outcome = self.opened.shell.run(id);
        if matches!(outcome, CommandOutcome::Failed { .. }) {
            return Err(format!("{id} failed: {outcome:?}"));
        }
        self.opened.shell.wait_until(|_| {
            self.answer_loads();
            self.requests().len() >= number
        });
        self.requests().get(number - 1).cloned().ok_or_else(|| format!("request {number} did not come: {outcome:?}, {}", self.status()))
    }

    /// Answers `request` with `outcome`, and returns the text after everything that comes of it.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    fn text_after(&self, request: &Value, outcome: &Value) -> Result<String, String> {
        self.opened.host.respond("organizeUsingsResponse", request, outcome).map_err(|error| error.to_string())?;
        self.settle();
        Ok(self.text())
    }

    /// Runs a command whose request is the one with the 1-based `number`, answers it rightly, and waits until the directives are in order.
    ///
    /// # Errors
    ///
    /// Returns why they are not.
    fn sort_again(&self, number: usize) -> Result<(), String> {
        let before = self.text();
        let request = self.ask(SORT, number)?;
        self.opened.host.respond("organizeUsingsResponse", &request, &organized(&[sorting_edit(&before)])).map_err(|error| error.to_string())?;
        let expected = before.replace(DIRECTIVES, IN_ORDER);
        if self.opened.shell.wait_until(|_| self.text() == expected) { Ok(()) } else { Err(format!("the text is {:?}, not {expected:?}", self.text())) }
    }

    /// Returns the text of the document.
    fn text(&self) -> String {
        self.opened.shell.active_state("text").as_str().unwrap_or_default().to_owned()
    }

    /// Returns whether the document counts as changed, and the steps that can be undone.
    fn changes(&self) -> (Value, Value) {
        let read = |name: &str| self.opened.shell.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default();
        (read("shell.documents").pointer("/documents/0/isDirty").cloned().unwrap_or_default(), read("shell.undo-steps"))
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.opened.shell.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
    }

    /// Returns what the state `editor.formatting` says about the last operation.
    fn last_operation(&self) -> Value {
        let state = self.opened.shell.context.read(|app| StateRegistry::read(app, "editor.formatting")).unwrap_or_default();
        state.get("operations").and_then(Value::as_array).and_then(|operations| operations.last()).cloned().unwrap_or_default()
    }

    /// Returns the status of the last operation.
    fn last_status(&self) -> Value {
        self.last_operation().get("status").cloned().unwrap_or_default()
    }
}

/// Covers USINGS-040: each command names the open document, its version, what it does, and the two choices as they are without a choice of the user.
#[test]
fn organize_usings_when_run_should_ask_for_the_open_version() {
    for (command, action) in [(SORT, "sort"), (REMOVE_AND_SORT, "removeAndSort")] {
        // Arrange
        let shell = UsingsShell::open().expect("the file opens");

        // Act
        let request = shell.ask(command, 1).expect("the directives are asked about");

        // Assert
        let opened = shell.opened.host.received("documentOpenedNotification").pop().expect("the document was opened");
        let expected = json!({
            "requestId": request.get("requestId"),
            "path": opened.get("path"),
            "version": opened.get("version"),
            "action": action,
            "systemFirst": true,
            "separateGroups": false,
        });
        assert_eq!(request, expected, "{command}");
    }
}

/// Covers USINGS-031, USINGS-041 and USINGS-043: the edits of a right answer are in UTF-16 code units of the version it is for, and are one step together, also
/// where they lie side by side or are many.
#[test]
fn answer_when_its_edits_fit_should_change_the_text_in_one_step() {
    // Arrange
    let first = place_of(USE, "B.Second");
    let second = place_of(USE, "A.First");
    let break_between = place_of(USE, "\nusing A").start;
    let many: &'static str = "using A.First;\n".repeat(70_000).leak();
    let cases: [(&str, Vec<Edit>, String); 4] = [
        ("one", vec![(place_of(USE, DIRECTIVES), IN_ORDER)], USE.replace(DIRECTIVES, IN_ORDER)),
        ("two", vec![(first.clone(), "A.First"), (second.clone(), "B.Second")], USE.replace(DIRECTIVES, "using A.First; // 𝄞\nusing B.Second;")),
        (
            "side by side",
            vec![(break_between..break_between + 1, ""), (break_between + 1..second.end + 1, "")],
            USE.replace(DIRECTIVES, "using B.Second; // 𝄞"),
        ),
        ("a megabyte", vec![(first.start - 6..first.start - 6, many)], USE.replace(DIRECTIVES, &format!("{many}{DIRECTIVES}"))),
    ];

    for (case, edits, expected) in cases {
        let shell = UsingsShell::open().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.ask(SORT, 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let edits: Vec<Value> = edits.iter().map(|edit| wire_edit(USE, edit)).collect();

        // Act
        let text = shell.text_after(&request, &organized(&edits)).expect("the application reads");

        // Assert
        assert!(text == expected, "case: {case}: the text has {} bytes in place of {}", text.len(), expected.len());
        assert_eq!(shell.last_status(), json!("finished"), "case: {case}");
        shell.opened.shell.run("edit.undo");
        assert!(shell.text() == USE, "case: {case}: one undo did not take back the whole answer");
    }
}

/// Covers USINGS-031 and USINGS-041: answers without edits, and without a result, change nothing, and a failure is told in the words of the language host.
#[test]
fn answer_when_there_is_nothing_to_apply_should_leave_the_document_unchanged() {
    // Arrange
    let cases = [
        ("no edits", organized(&[]), "finished", ""),
        ("cancelled", json!({ "kind": "cancelled" }), "cancelled", ""),
        ("failed", json!({ "kind": "failed", "message": "a semicolon is missing 𝄞" }), "failed", "a semicolon is missing 𝄞"),
    ];

    for (case, outcome, status, told) in cases {
        for command in [SORT, REMOVE_AND_SORT] {
            let shell = UsingsShell::open().unwrap_or_else(|reason| panic!("case: {case}, {command}: {reason}"));
            let before = shell.changes();
            let request = shell.ask(command, 1).unwrap_or_else(|reason| panic!("case: {case}, {command}: {reason}"));

            // Act
            let text = shell.text_after(&request, &outcome).expect("the application reads");

            // Assert
            assert_eq!((text.as_str(), shell.changes()), (USE, before), "case: {case}, {command}");
            assert_eq!(shell.last_status(), json!(status), "case: {case}, {command}");
            assert!(shell.status().contains(told), "case: {case}, {command}: the status bar says {:?}", shell.status());
            shell.sort_again(2).unwrap_or_else(|reason| panic!("case: {case}, {command}: {reason}"));
        }
    }
}

/// Returns answers for [`USE`] that must be refused whole, each with what is wrong with it. Most have an edit that would be right alone.
fn refused_answers() -> Vec<(&'static str, Value)> {
    let good = || wire_edit(USE, &(place_of(USE, "A.First"), "C.Third"));
    let edit = |start: usize, end: usize, text: &str| json!({ "start": start, "end": end, "text": text });
    let start = units(USE, place_of(USE, "A.First").start);
    let clef = units(USE, place_of(USE, "𝄞").start) + 1;
    let later_clef = units(USE, USE.rfind('𝄞').unwrap_or_default()) + 1;
    let length = units(USE, USE.len());
    let cases = vec![
        ("behind the end of the text", vec![good(), edit(length + 1, length + 1, " ")]),
        ("over the end of the text", vec![good(), edit(length - 1, length + 1, "")]),
        ("in bytes, not in units", vec![good(), edit(USE.len(), USE.len(), "\n")]),
        ("at the largest place", vec![good(), json!({ "start": u32::MAX, "end": u32::MAX, "text": "" })]),
        ("to the largest place", vec![json!({ "start": 0, "end": u32::MAX, "text": "" })]),
        ("an end before the start", vec![good(), edit(length, length - 1, "")]),
        ("overlapping", vec![good(), edit(start + 1, start + 9, "")]),
        ("the same edit twice", vec![good(), good()]),
        ("one inside another", vec![edit(start - 6, start + 8, ""), good()]),
        ("out of order", vec![good(), wire_edit(USE, &(place_of(USE, "B.Second"), "D.Fourth"))]),
        ("inside a character", vec![edit(clef, clef, " "), good()]),
        ("from inside a character", vec![edit(clef, clef + 1, ""), good()]),
        ("into a character", vec![edit(clef - 1, clef, ""), good()]),
        ("inside a character behind the directives", vec![good(), edit(later_clef, later_clef, " ")]),
        ("16 megabytes that do not fit", vec![edit(length, length + 1, &"a".repeat(16 * 1_048_576))]),
        ("100,000 edits over one another", vec![edit(0, length, ""); 100_000]),
    ];
    cases.into_iter().map(|(case, edits)| (case, organized(&edits))).collect()
}

/// Covers USINGS-034 and USINGS-043: an answer with one wrong edit is refused whole, one line says so, and the next right answer is taken as usual.
#[test]
fn answer_when_an_edit_is_wrong_should_be_refused_whole() {
    // Arrange
    let cases = refused_answers();

    for (case, outcome) in cases {
        let shell = UsingsShell::open().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = shell.changes();
        let request = shell.ask(REMOVE_AND_SORT, 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.text_after(&request, &outcome).expect("the application reads");
        // Many megabytes take longer to read than the application takes to settle.
        shell.opened.shell.wait_until(|_| shell.status().contains(REFUSED));

        // Assert
        assert_eq!((shell.text().as_str(), shell.changes()), (USE, before), "case: {case}");
        let status = shell.status();
        assert!(status.contains(REFUSED) && !status.contains(['\r', '\n']), "case: {case}: the status bar says {status:?}");
        let operation = shell.last_operation();
        assert_eq!(operation.get("status"), Some(&json!("failed")), "case: {case}: {operation}");
        assert!(operation.get("message").and_then(Value::as_str).is_some_and(|message| !message.is_empty()), "case: {case}: {operation}");
        shell.sort_again(2).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers USINGS-041 to USINGS-043 and rule 26 of AGENTS.md: a line that is no answer of this protocol changes nothing, and the next request works.
#[test]
fn answer_when_it_is_not_of_the_protocol_should_change_nothing() {
    // Arrange
    let right = organized(&[sorting_edit(USE)]);
    let with = |name: &str, value: Value| {
        let mut outcome = right.clone();
        if let Some(fields) = outcome.as_object_mut() {
            fields.insert(name.to_owned(), value);
        }
        outcome
    };
    let of_formatting = json!({ "kind": "formatted", "edits": [sorting_edit(USE)] });
    let cases = [
        ("an unknown name of what is left undone", "organizeUsingsResponse", with("leftUndone", json!(["everything"]))),
        ("a negative number of the removed", "organizeUsingsResponse", with("removedCount", json!(-1))),
        ("a field that nobody knows", "organizeUsingsResponse", with("isSorted", json!(true))),
        ("a negative place", "organizeUsingsResponse", with("edits", json!([{ "start": -1, "end": 0, "text": "" }]))),
        ("the answer to another request", "formatResponse", of_formatting),
    ];

    for (case, message_type, outcome) in cases {
        let shell = UsingsShell::open().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = shell.changes();
        let request = shell.ask(SORT, 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.opened.host.respond(message_type, &request, &outcome).expect("the application reads");
        shell.settle();

        // Assert
        assert_eq!((shell.text().as_str(), shell.changes()), (USE, before), "case: {case}");
        shell.sort_again(2).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers USINGS-033: a change of the text, wherever it is and also when it is taken back, cancels the request, and the late answer is dropped.
#[test]
fn insert_text_when_the_directives_are_waited_for_should_cancel_the_request_and_drop_its_answer() {
    // Arrange
    let cases = [("below", USE.len(), false), ("above", 0, false), ("in a directive", place_of(USE, "A.First").end, false), ("taken back", USE.len(), true)];

    for (case, place, is_undone) in cases {
        let shell = UsingsShell::open().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.ask(REMOVE_AND_SORT, 1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.opened.replace(&(place..place), "x");
        if is_undone {
            shell.opened.shell.run("edit.undo");
        }

        // Assert
        let changed = shell.text();
        assert_eq!(changed == USE, is_undone, "case: {case}: {changed:?}");
        assert!(shell.opened.shell.wait_until(|_| shell.opened.host.is_cancelled(&request)), "case: {case}: the request was not cancelled");
        assert_eq!(shell.last_status(), json!("cancelled"), "case: {case}");
        let text = shell.text_after(&request, &organized(&[sorting_edit(USE)])).expect("the application reads");
        assert_eq!(text, changed, "case: {case}: an answer for an old text was used");
    }
}

/// Covers USINGS-033: a new run takes the place of the one that waits, whose late answer is not used, whichever of the commands both are.
#[test]
fn organize_usings_when_another_run_waits_should_take_its_place() {
    for (first_command, second_command) in [(SORT, REMOVE_AND_SORT), (REMOVE_AND_SORT, SORT), (SORT, SORT)] {
        // Arrange
        let shell = UsingsShell::open().expect("the file opens");
        let first = shell.ask(first_command, 1).expect("the first run asks");

        // Act
        let second = shell.ask(second_command, 2).expect("the second run asks");

        // Assert
        let case = format!("{first_command}, then {second_command}");
        assert!(shell.opened.shell.wait_until(|_| shell.opened.host.is_cancelled(&first)), "{case}: the first request was not cancelled");
        assert!(!shell.opened.host.is_cancelled(&second), "{case}: the second request was cancelled");
        let late = organized(&[wire_edit(USE, &(place_of(USE, "A.First"), "C.Third"))]);
        assert_eq!(shell.text_after(&first, &late).as_deref(), Ok(USE), "{case}: the answer to a cancelled request was used");
        let sorted = USE.replace(DIRECTIVES, IN_ORDER);
        assert_eq!(shell.text_after(&second, &organized(&[sorting_edit(USE)])), Ok(sorted), "{case}: the answer to the second request was not used");
    }
}

/// Covers USINGS-043: an answer that nobody asked for, or that comes a second time, changes nothing and is not spoken of.
#[test]
fn answer_when_nobody_asked_for_it_should_be_ignored() {
    // Arrange
    let shell = UsingsShell::open().expect("the file opens");
    let outcome = organized(&[sorting_edit(USE)]);
    let unknown = json!({ "requestId": u64::MAX });
    let quiet = shell.status();

    // Act
    let without_request = shell.text_after(&unknown, &outcome);

    // Assert
    assert_eq!((without_request.as_deref(), shell.status()), (Ok(USE), quiet), "an answer was used before anything was asked");
    let request = shell.ask(SORT, 1).expect("the directives are asked about");
    assert_eq!(shell.text_after(&unknown, &outcome).as_deref(), Ok(USE), "an answer to no request was used");
    assert_eq!(shell.last_status(), json!("running"), "an answer to no request ended the one that waits");
    let sorted = USE.replace(DIRECTIVES, IN_ORDER);
    assert_eq!(shell.text_after(&request, &outcome).as_ref(), Ok(&sorted), "the answer after it was not used");
    assert_eq!(shell.text_after(&request, &outcome).as_ref(), Ok(&sorted), "the second answer to a request was used");
}

/// Covers USINGS-032 and USINGS-033: while no answer comes the status bar says what is waited for, and the editor takes what is typed.
#[test]
fn organize_usings_when_no_answer_comes_should_leave_the_editor_usable() {
    for (command, waiting) in [(SORT, "Sorting using directives..."), (REMOVE_AND_SORT, "Removing and sorting using directives...")] {
        // Arrange
        let shell = UsingsShell::open().expect("the file opens");
        shell.ask(command, 1).expect("the directives are asked about");
        shell.settle();
        let before = (shell.text(), shell.status(), shell.last_status());

        // Act
        shell.opened.replace(&(USE.len()..USE.len()), "x");

        // Assert
        assert_eq!(before, (USE.to_owned(), waiting.to_owned(), json!("running")), "{command}");
        assert_eq!(shell.text(), format!("{USE}x"), "{command}");
        shell.sort_again(2).unwrap_or_else(|reason| panic!("{command}: {reason}"));
    }
}

/// Covers USINGS-033 and rule 26 of AGENTS.md: when the host ends before it answers, the text stays, the run fails with a reason, and the next one asks the
/// host that is started then.
#[test]
fn organize_usings_when_the_host_ends_should_fail_and_ask_the_next_host() {
    for command in [SORT, REMOVE_AND_SORT] {
        // Arrange
        let shell = UsingsShell::open().expect("the file opens");
        let before = shell.changes();
        shell.ask(command, 1).expect("the directives are asked about");

        // Act
        shell.opened.host.stop();

        // Assert
        let has_ended = shell.opened.shell.wait_until(|_| shell.last_status() != json!("running"));
        let operation = shell.last_operation();
        assert!(has_ended && operation.get("status") == Some(&json!("failed")), "{command}: {operation}");
        assert!(operation.get("message").and_then(Value::as_str).is_some_and(|message| !message.is_empty()), "{command}: {operation}");
        assert_eq!((shell.text().as_str(), shell.changes()), (USE, before), "{command}");
        assert!(!shell.status().is_empty() && !shell.status().ends_with("..."), "{command}: the status bar says {:?}", shell.status());
        shell.sort_again(2).unwrap_or_else(|reason| panic!("{command}: {reason}"));
    }
}
