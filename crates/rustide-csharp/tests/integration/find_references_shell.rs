//! [`ReferencesShell`]: the application with a C# file open, the window for results and a language host that the test plays, for the tests of finding references.

use std::ops::Range;

use gpui::AppContext as _;
use rustide_editor_view::register_symbol_results_window;
use rustide_user_interface::{DockingService, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    diagnostics_shell::{DiagnosticsShell, place_of},
    scripted_host::ScriptedHost,
};

/// A C# file that uses `Shelf` three times, behind characters of several bytes and units.
pub(crate) const USE: &str = "class Use\n{\n    // é𝄞\n    Shelf first; Shelf second;\n    Shelf third;\n}\n";

/// A place of a result as the window lists it: the name of its file, its line and its column.
pub(crate) type Shown = (String, u64, u64);

/// Returns the 1-based line and column of the byte `offset` of `text`, the column in UTF-16 code units.
#[expect(clippy::expect_used, reason = "the tests name only places at whole characters of the text")]
fn position_of(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).expect("a place is at a whole character");
    let line_start = before.rfind('\n').map_or(0, |line_break| line_break + 1);
    let column = before.get(line_start..).map_or(0, |line| line.encode_utf16().count()) + 1;
    (before.matches('\n').count() + 1, column)
}

/// Returns the bytes of the name `Shelf` in front of `variable` in `text`.
pub(crate) fn name_before(text: &str, variable: &str) -> Range<usize> {
    let start = place_of(text, &format!("Shelf {variable}")).start;
    start..start + "Shelf".len()
}

/// Returns how the window lists the bytes `name` of `text`, the text of the file `file`.
pub(crate) fn shown_at(file: &str, text: &str, name: &Range<usize>) -> Shown {
    let (line, column) = position_of(text, name.start);
    (file.to_owned(), line as u64, column as u64)
}

/// Returns the batch of the search `request` with `definitions` and `places`, as it is on the wire.
pub(crate) fn batch(request: &Value, definitions: &[Value], places: &[Value]) -> Value {
    json!({ "type": "referencesFoundNotification", "body": { "requestId": request.get("requestId"), "definitions": definitions, "places": places } })
}

/// Returns the outcome of a search for `symbol` that found everything.
pub(crate) fn completed(symbol: &str) -> Value {
    json!({ "kind": "completed", "symbol": symbol, "hasMore": false })
}

/// Returns a definition with the number `number`, whose code names `name`, as it is on the wire. It is of a library.
pub(crate) fn definition(number: u32, name: &str) -> Value {
    let code =
        json!([{ "text": "class", "classification": "keyword" }, { "text": " ", "classification": null }, { "text": name, "classification": "type.class" }]);
    json!({ "number": number, "code": code, "icon": "class", "path": null, "line": null, "column": null })
}

/// The application with the file `Use.cs` open, the window for results, and the language host that the test plays.
pub(crate) struct ReferencesShell {
    /// The application and the host.
    pub(crate) opened: DiagnosticsShell,
}

impl ReferencesShell {
    /// Opens a file with the text [`USE`].
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request to find references is told at once, because no test needs to wait for one then.
    pub(crate) fn open() -> Result<Self, String> {
        if !ScriptedHost::is_find_references_request_known() {
            return Err("the protocol has no request to find references".to_owned());
        }
        let opened = DiagnosticsShell::new(USE)?;
        opened.shell.context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            register_symbol_results_window(app, &docking).map_err(|error| error.to_string())
        })?;
        opened.show("Use.cs")?;
        Ok(Self { opened })
    }

    /// Opens a file with the text [`USE`] and starts a search for the first name in it. Returns the request for it too.
    ///
    /// # Errors
    ///
    /// Returns why that did not work, as [`ReferencesShell::open`] does.
    pub(crate) fn open_and_search() -> Result<(Self, Value), String> {
        let shell = Self::open()?;
        let request = shell.search(1)?;
        Ok((shell, request))
    }

    /// Finds the references of the first `Shelf` of [`USE`], and returns the body of the request with the 1-based `number`.
    ///
    /// # Errors
    ///
    /// Returns that it did not come.
    pub(crate) fn search(&self, number: usize) -> Result<Value, String> {
        let caret = name_before(USE, "first").start;
        self.opened.select(&(caret..caret));
        self.opened.shell.run("edit.find-all-references");
        let requests = || self.opened.host.received("findReferencesRequest");
        self.opened.shell.wait_until(|_| requests().len() >= number);
        requests().get(number - 1).cloned().ok_or_else(|| format!("request {number} to find references did not come"))
    }

    /// Returns the bytes `name` of `text`, the text of the file `file`, as a place of the definition 0 on the wire.
    pub(crate) fn place(&self, file: &str, text: &str, name: &Range<usize>) -> Value {
        let ((line, column), (_, end_column)) = (position_of(text, name.start), position_of(text, name.end));
        let whole = text.lines().nth(line - 1).unwrap_or_default();
        let code = whole.trim_start();
        let start = column - 1 - (whole.len() - code.len());
        json!({
            "definition": 0,
            "project": "Shop",
            "path": self.opened.shell.path_of(file),
            "startLine": line,
            "startColumn": column,
            "endLine": line,
            "endColumn": end_column,
            "kind": "other",
            "code": [{ "text": code, "classification": null }],
            "codeStart": start,
            "codeEnd": start + end_column - column,
        })
    }

    /// Returns the name in front of `variable` in [`USE`], as a place on the wire.
    pub(crate) fn place_before(&self, variable: &str) -> Value {
        self.place("Use.cs", USE, &name_before(USE, variable))
    }

    /// Sends `message` to the application.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    pub(crate) fn send(&self, message: &Value) -> Result<(), String> {
        self.opened.host.send(message).map_err(|error| error.to_string())
    }

    /// Ends the search `request` with `outcome`.
    ///
    /// # Errors
    ///
    /// Returns why the application did not read it.
    pub(crate) fn answer(&self, request: &Value, outcome: &Value) -> Result<(), String> {
        self.opened.host.respond("findReferencesResponse", request, outcome).map_err(|error| error.to_string())
    }

    /// Returns the state of the window for results.
    pub(crate) fn state(&self) -> Value {
        self.opened.shell.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or_default()
    }

    /// Returns the state of the window for results as text, in which the folder of the files has the same name for every shell.
    pub(crate) fn comparable_state(&self) -> String {
        let folder = json!(self.opened.shell.folder.path()).to_string();
        self.state().to_string().replace(folder.trim_matches('"'), "folder")
    }

    /// Returns the places that the window lists, sorted.
    pub(crate) fn shown(&self) -> Vec<Shown> {
        let state = self.state();
        let locations = state.get("locations").and_then(Value::as_array).into_iter().flatten();
        let mut shown: Vec<Shown> = locations
            .filter_map(|location| Some((location.get("file")?.as_str()?.to_owned(), location.get("line")?.as_u64()?, location.get("column")?.as_u64()?)))
            .collect();
        shown.sort();
        shown
    }

    /// Waits until the window lists the places `expected`, which are sorted, and no others.
    ///
    /// # Errors
    ///
    /// Returns what it lists instead.
    pub(crate) fn wait_for(&self, expected: &[Shown]) -> Result<(), String> {
        if self.opened.shell.wait_until(|_| self.shown() == expected) { Ok(()) } else { Err(format!("the window lists {:?}, not {expected:?}", self.shown())) }
    }

    /// Returns how many batches of the search `request` the application says that it took.
    pub(crate) fn taken(&self, request: &Value) -> u64 {
        let mut taken = self.opened.host.received("referencesTakenNotification");
        taken.retain(|notification| notification.get("requestId") == request.get("requestId"));
        taken.iter().filter_map(|notification| notification.get("batchCount")?.as_u64()).sum()
    }

    /// Returns what the status bar says.
    pub(crate) fn status(&self) -> String {
        self.opened.shell.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
    }
}
