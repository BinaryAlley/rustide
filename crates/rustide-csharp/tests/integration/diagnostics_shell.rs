//! [`DiagnosticsShell`]: the application with a C# file open and a language host that the test plays, for the tests of errors, warnings and messages in the text.

use std::ops::Range;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    scripted_host::ScriptedHost,
};

/// The setting for the wavy lines (DIAG-035).
pub(crate) const SHOW_ERROR_SQUIGGLES: Setting<bool> = Setting { name: "editor.show-error-squiggles", default: true, description: "" };

/// The other file of every shell.
pub(crate) const OTHER: &str = "class Other;\n";

/// Something that the compiler found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    /// Its place, in bytes of the text.
    pub(crate) place: Range<usize>,
    /// Its id.
    pub(crate) id: &'static str,
    /// Its severity: `error`, `warning` or `message`.
    pub(crate) severity: &'static str,
    /// Its message.
    pub(crate) message: String,
    /// The address of its help.
    pub(crate) help_address: Option<&'static str>,
}

impl Diagnostic {
    /// Returns one of `severity` at `place`, whose id and message tell the severity.
    pub(crate) fn new(severity: &'static str, place: Range<usize>) -> Self {
        let id = match severity {
            "error" => "CS0103",
            "warning" => "CS0219",
            _ => "CS0168",
        };
        Self { place, id, severity, message: format!("this is {severity} {id}"), help_address: None }
    }

    /// Returns this one at `place`.
    pub(crate) fn at(&self, place: Range<usize>) -> Self {
        Self { place, ..self.clone() }
    }
}

/// Returns the bytes of `text` that hold `piece`.
#[expect(clippy::expect_used, reason = "the tests look only for pieces that they wrote into the text")]
pub(crate) fn place_of(text: &str, piece: &str) -> Range<usize> {
    let start = text.find(piece).expect("the text holds the piece");
    start..start + piece.len()
}

/// Returns the answer of a language host that found `diagnostics` in `text`, in UTF-16 code units.
#[expect(clippy::expect_used, reason = "the tests put diagnostics only at whole characters of the text")]
pub(crate) fn outcome_of(text: &str, diagnostics: &[Diagnostic]) -> Value {
    let units = |range: Range<usize>| text.get(range).expect("a place is at whole characters").encode_utf16().count();
    let found: Vec<Value> = diagnostics
        .iter()
        .map(|diagnostic| {
            json!({
                "start": units(0..diagnostic.place.start),
                "length": units(diagnostic.place.clone()),
                "id": diagnostic.id,
                "severity": diagnostic.severity,
                "message": diagnostic.message,
                "helpAddress": diagnostic.help_address,
            })
        })
        .collect();
    json!({ "kind": "completed", "diagnostics": found, "omittedCount": 0, "isSyntaxOnly": false })
}

/// Returns what the state of a document says about `diagnostics` (DIAG-036), none of which were left out, for a file of a project. `is_current` says whether
/// they are the answer for the text as it is.
pub(crate) fn state_of(diagnostics: &[Diagnostic], is_current: bool) -> Value {
    let items: Vec<Value> = diagnostics
        .iter()
        .map(|diagnostic| {
            json!({
                "start": diagnostic.place.start,
                "end": diagnostic.place.end,
                "id": diagnostic.id,
                "severity": diagnostic.severity,
                "message": diagnostic.message,
                "helpAddress": diagnostic.help_address,
            })
        })
        .collect();
    json!({ "items": items, "omittedCount": 0, "isSyntaxOnly": false, "isCurrent": is_current })
}

/// The application with the file `Use.cs` open, and the language host that the test plays. `Other.cs` lies beside it.
pub(crate) struct DiagnosticsShell {
    /// The application.
    pub(crate) shell: CSharpShell,
    /// The language host.
    pub(crate) host: ScriptedHost,
}

impl DiagnosticsShell {
    /// Creates the application, with `text` in the file `Use.cs`, which is not open yet.
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request for diagnostics is told at once, because no test needs to wait for one then.
    pub(crate) fn new(text: &str) -> Result<Self, String> {
        if !ScriptedHost::is_diagnostics_request_known() {
            return Err("the protocol has no request for diagnostics".to_owned());
        }
        let host = ScriptedHost::default();
        let shell = CSharpShell::new(host.connector(), no_host(), &[("Use.cs", text), ("Other.cs", OTHER)])?;
        Ok(Self { shell, host })
    }

    /// Opens a file with the text `text`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work, as [`DiagnosticsShell::new`] does.
    pub(crate) fn open(text: &str) -> Result<Self, String> {
        let opened = Self::new(text)?;
        opened.show("Use.cs")?;
        Ok(opened)
    }

    /// Opens a file with the text `text`, in which the language host finds `diagnostics`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn open_with(text: &str, diagnostics: &[Diagnostic]) -> Result<Self, String> {
        let opened = Self::open(text)?;
        opened.find(text, diagnostics)?;
        Ok(opened)
    }

    /// Waits for the first request and answers it with `diagnostics` of `text`, until the state has them.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    pub(crate) fn find(&self, text: &str, diagnostics: &[Diagnostic]) -> Result<(), String> {
        let request = self.request(1)?;
        self.answer(&request, &outcome_of(text, diagnostics))?;
        self.wait_for(&state_of(diagnostics, true))
    }

    /// Opens the file `name`, or shows it when it is open.
    ///
    /// # Errors
    ///
    /// Returns what came of it when it was not opened.
    pub(crate) fn show(&self, name: &str) -> Result<(), String> {
        let outcome = self.shell.open_file(name);
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{name} did not open: {outcome:?}")) }
    }

    /// Returns the bodies of all requests for the diagnostics of the file `name` so far.
    pub(crate) fn requests_about(&self, name: &str) -> Vec<Value> {
        let mut requests = self.host.received("diagnosticsRequest");
        requests.retain(|request| request.get("path").and_then(Value::as_str).is_some_and(|path| path.ends_with(name)));
        requests
    }

    /// Returns the bodies of all requests for the diagnostics of `Use.cs` so far.
    pub(crate) fn requests(&self) -> Vec<Value> {
        self.requests_about("Use.cs")
    }

    /// Waits for the request about `Use.cs` with the 1-based `number`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    pub(crate) fn request(&self, number: usize) -> Result<Value, String> {
        self.request_about("Use.cs", number)
    }

    /// Waits for the request about the file `name` with the 1-based `number`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    pub(crate) fn request_about(&self, name: &str, number: usize) -> Result<Value, String> {
        self.shell.wait_until(|_| self.requests_about(name).len() >= number);
        self.requests_about(name).get(number - 1).cloned().ok_or_else(|| format!("request {number} for the diagnostics of {name} did not come"))
    }

    /// Waits for a request for a newer version of the text than that of `request`, and returns its body.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    pub(crate) fn newer_request(&self, request: &Value) -> Result<Value, String> {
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
    pub(crate) fn answer(&self, request: &Value, outcome: &Value) -> Result<(), String> {
        self.host.respond("diagnosticsResponse", request, outcome).map_err(|error| error.to_string())
    }

    /// Returns what the state of the active document says about its diagnostics.
    pub(crate) fn state(&self) -> Value {
        self.shell.active_state("diagnostics")
    }

    /// Waits until the state says `expected`.
    ///
    /// # Errors
    ///
    /// Returns what it says instead.
    pub(crate) fn wait_for(&self, expected: &Value) -> Result<(), String> {
        if self.shell.wait_until(|_| self.state() == *expected) { Ok(()) } else { Err(format!("the state is {}, not {expected}", self.state())) }
    }

    /// Runs the command `id` with `arguments`, as a person does.
    pub(crate) fn run_with(&self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.shell.context.run_until_parked();
        outcome
    }

    /// Types `text` at the caret of the document `Use.cs`, also while a peek view has the keyboard.
    pub(crate) fn type_into_document(&self, text: &str) -> CommandOutcome {
        let path = self.shell.path_of("Use.cs").to_string_lossy().into_owned();
        self.run_with("editor.insert-text", &[("path", &path), ("text", text)])
    }

    /// Peeks at the definition of the name at the byte `offset`, which the language host says is in the 1-based `columns` of the first line of the file `name`.
    ///
    /// # Errors
    ///
    /// Returns why no view was opened.
    pub(crate) fn peek_at(&self, offset: usize, name: &str, columns: Range<u32>) -> Result<(), String> {
        self.select(&(offset..offset));
        let outcome = self.shell.run("edit.peek-definition");
        if outcome != CommandOutcome::Completed {
            return Err(format!("the definition cannot be peeked at: {outcome:?}"));
        }
        self.shell.wait_until(|_| !self.host.received("symbolLocationRequest").is_empty());
        let request = self.host.received("symbolLocationRequest").pop().ok_or("the definition was not asked for")?;
        let place =
            json!({ "path": self.shell.path_of(name), "startLine": 1, "startColumn": columns.start, "endLine": 1, "endColumn": columns.end, "code": [] });
        let found = json!({ "kind": "completed", "symbol": "Peeked", "locations": [place] });
        self.host.respond("symbolLocationResponse", &request, &found).map_err(|error| error.to_string())?;
        let is_open = self.shell.wait_until(|shell| !shell.active_state("peekDefinition").is_null());
        self.shell.settle();
        if is_open { Ok(()) } else { Err("the view did not open".to_owned()) }
    }

    /// Selects the bytes `place`.
    pub(crate) fn select(&self, place: &Range<usize>) {
        self.run_with("editor.set-selection", &[("anchor", &place.start.to_string()), ("head", &place.end.to_string())]);
    }

    /// Types `text` in the place of the bytes `place`.
    pub(crate) fn replace(&self, place: &Range<usize>, text: &str) {
        self.select(place);
        self.run_with("editor.insert-text", &[("text", text)]);
    }

    /// Switches `setting`.
    pub(crate) fn choose(&self, setting: &Setting<bool>, is_on: bool) {
        self.shell.context.update(|app| SettingsRegistry::set(app, setting, is_on));
        self.shell.context.run_until_parked();
    }
}
