//! [`WatchShell`]: the shell with a language that reads expressions, for the tests of the windows Watch 1 to Watch 4 (specs/debugger/variables.md).

use std::{cell::Cell, sync::Arc};

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::{EvaluationPart, EvaluationStep, ExpressionSymbol, ReadExpressionOutcome, Utf16Offset};
use rustide_user_interface::{ExpressionReaders, fixtures::FakeExpressionReader};
use serde_json::{Value, json};

use crate::variables_shell::{LOCALS, VariablesShell, frame, plain, text_in};

/// The state of the window Watch 1.
pub(crate) const WATCH: &str = "debug.watch-1";

/// The state of the window Watch 2.
pub(crate) const SECOND_WATCH: &str = "debug.watch-2";

/// The shell with a language service that the test plays.
pub(crate) struct WatchShell {
    /// The shell.
    pub(crate) shell: VariablesShell,
    /// The language service.
    pub(crate) reader: FakeExpressionReader,
    /// The version of the text that the language service has. Each new answer is about a new text, because an answer about the same one is kept.
    version: Cell<u64>,
}

impl WatchShell {
    /// Sets up the shell with Watch 1 in view, without a session.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let shell = VariablesShell::new()?;
        shell.fake_adapter.set_frames(vec![frame(1, "Add"), frame(2, "Main")]);
        shell.fake_adapter.set_variables(1, vec![plain("total", "4", "int")]);
        let reader = FakeExpressionReader::default();
        let registered = Arc::new(reader.clone());
        shell.context.update(|app| ExpressionReaders::register(app, registered));
        shell.run("view.watch-1", &[]);
        Ok(Self { shell, reader, version: Cell::new(0) })
    }

    /// Sets up the shell with a program that is paused in the method `Add`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused() -> Result<(Self, FakeDebuggedProgram), String> {
        let watched = Self::new()?;
        let program = watched.shell.begin()?;
        watched.pause(&program)?;
        Ok((watched, program))
    }

    /// Lets `program` pause and waits until every watch in view is evaluated.
    ///
    /// # Errors
    ///
    /// Returns that something does not come.
    pub(crate) fn pause(&self, program: &FakeDebuggedProgram) -> Result<(), String> {
        self.shell.pause(program)?;
        if self.settle() { Ok(()) } else { Err(format!("the watches are not evaluated: {}", self.shell.state(WATCH))) }
    }

    /// Lets `program` run on, and returns whether it does.
    pub(crate) fn run_on(&self, program: &FakeDebuggedProgram) -> bool {
        program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
        self.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running")))
    }

    /// Waits until nothing is asked for any more, and returns whether that happened.
    pub(crate) fn settle(&self) -> bool {
        self.shell.wait_until(|waiting| {
            let is_fetching = |state: &str| waiting.state(state).get("isFetching") == Some(&json!(true));
            ![LOCALS, WATCH, SECOND_WATCH].into_iter().any(is_fetching)
        })
    }

    /// Makes the language read `expression` as `symbol` of the type `type_name` that changes something if `has_effects` says so, and the debugger give it
    /// `values`, one each time.
    pub(crate) fn knows(&self, expression: &str, (symbol, type_name, has_effects): (ExpressionSymbol, &str, bool), values: &[&str]) {
        let plan = EvaluationStep::Ask { parts: vec![EvaluationPart::Text(expression.to_owned())], may_be_exception: false };
        let read = ReadExpressionOutcome::Readable { symbol, type_name: Some(type_name.to_owned()), has_effects, can_be_set: false, plan };
        self.change_text();
        self.reader.set_answer(expression, Ok(read));
        self.shell.fake_adapter.set_values(expression, values);
    }

    /// Gives the language service another version of the text.
    fn change_text(&self) {
        self.version.set(self.version.get() + 1);
        self.reader.set_version(Some(self.version.get()));
    }

    /// Makes `expression` a variable of the type `int` with `values`.
    pub(crate) fn knows_variable(&self, expression: &str, values: &[&str]) {
        self.knows(expression, (ExpressionSymbol::Variable, "int", false), values);
    }

    /// Makes `expression` a call that changes the program and returns `values`.
    pub(crate) fn knows_call(&self, expression: &str, values: &[&str]) {
        self.knows(expression, (ExpressionSymbol::Method, "int", true), values);
    }

    /// Makes the language find `expression` wrong.
    pub(crate) fn finds_wrong(&self, expression: &str) {
        self.change_text();
        let (start, end) = (Utf16Offset::new(0), Utf16Offset::new(1));
        let message = format!("The name '{expression}' is unknown here");
        self.reader.set_answer(expression, Ok(ReadExpressionOutcome::Wrong { message, code: "CS0103".to_owned(), start, end, is_in_value: false }));
    }

    /// Adds `expression` to Watch 1 and waits until it is evaluated.
    pub(crate) fn add(&self, expression: &str) -> CommandOutcome {
        let outcome = self.shell.run("watch.add", &[("expression", expression), ("window", "watch-1")]);
        self.settle();
        outcome
    }

    /// Runs `command` on the row of Watch 1 called `name` and waits until everything is evaluated.
    pub(crate) fn run_on_row(&self, command: &'static str, name: &str) -> CommandOutcome {
        let outcome = self.shell.run(command, &[("row", &self.id_of(name)), ("window", "watch-1")]);
        self.settle();
        outcome
    }

    /// Runs `command` on the row of Watch 1 called `name` without waiting for what is evaluated.
    pub(crate) fn run_on_row_at_once(&self, command: &'static str, name: &str) -> CommandOutcome {
        self.shell.run(command, &[("row", &self.id_of(name)), ("window", "watch-1")])
    }

    /// Returns the first row of Watch 1 called `name`, or null.
    pub(crate) fn row(&self, name: &str) -> Value {
        self.shell.rows(WATCH).into_iter().find(|row| text_in(row, "name") == name).unwrap_or_default()
    }

    /// Returns what the commands call the first row of Watch 1 called `name`.
    pub(crate) fn id_of(&self, name: &str) -> String {
        text_in(&self.row(name), "id")
    }

    /// Returns the value of the row of Watch 1 called `name`, and whether it is dimmed.
    pub(crate) fn value_of(&self, name: &str) -> (String, bool) {
        let row = self.row(name);
        (text_in(&row, "value"), row.get("isDimmed") == Some(&json!(true)))
    }

    /// Returns whether `field` is true in the row of Watch 1 called `name`.
    pub(crate) fn is(&self, name: &str, field: &str) -> bool {
        self.row(name).get(field) == Some(&json!(true))
    }

    /// Returns the names in the rows of Watch 1.
    pub(crate) fn names(&self) -> Vec<String> {
        self.shell.names(WATCH)
    }
}

/// Returns the expressions that the debugger of `program` was asked for, in their order.
pub(crate) fn evaluated(program: &FakeDebuggedProgram) -> Vec<String> {
    let expression = |request| if let AdapterRequest::Evaluate { expression, .. } = request { Some(expression) } else { None };
    program.requests().into_iter().filter_map(expression).collect()
}

/// Returns how often the debugger of `program` was asked for `expression`.
pub(crate) fn count_of(program: &FakeDebuggedProgram, expression: &str) -> usize {
    evaluated(program).iter().filter(|asked| *asked == expression).count()
}
