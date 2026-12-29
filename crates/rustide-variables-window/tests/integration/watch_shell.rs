//! [`WatchShell`]: the shell with a language that reads expressions, for the tests of the windows Watch 1 to Watch 4 (specs/debugger/variables.md).

use std::{cell::Cell, sync::Arc};

use gpui::VisualTestContext;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::{EvaluationPart, EvaluationStep, ExpressionSymbol, ReadExpressionOutcome, Utf16Offset};
use rustide_user_interface::{
    CommandDispatcher, ExpressionReaders,
    fixtures::{FakeExpressionReader, switch_mcp},
};
use serde_json::{Value, json};

use crate::variables_shell::{AUTOS, LOCALS, VariablesShell, frame, plain, text_in};

/// The state of the window Watch 1.
pub(crate) const WATCH: &str = "debug.watch-1";

/// The state of the window Watch 2.
pub(crate) const SECOND_WATCH: &str = "debug.watch-2";

/// The state of Quick Watch.
pub(crate) const QUICK_WATCH: &str = "debug.quick-watch";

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
            ![LOCALS, WATCH, SECOND_WATCH, QUICK_WATCH].into_iter().any(is_fetching)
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

    /// Returns what the language says of the call `expression`, which returns an `int` and can change the program.
    pub(crate) fn call(expression: &str) -> ReadExpressionOutcome {
        let plan = EvaluationStep::Ask { parts: vec![EvaluationPart::Text(expression.to_owned())], may_be_exception: false };
        ReadExpressionOutcome::Readable { symbol: ExpressionSymbol::Method, type_name: Some("int".to_owned()), has_effects: true, can_be_set: false, plan }
    }

    /// Returns what the language says of the variable `expression` of the type `type_name`, which can be set.
    pub(crate) fn settable(expression: &str, type_name: &str) -> ReadExpressionOutcome {
        let plan = EvaluationStep::Ask { parts: vec![EvaluationPart::Text(expression.to_owned())], may_be_exception: true };
        ReadExpressionOutcome::Readable {
            symbol: ExpressionSymbol::Variable,
            type_name: Some(type_name.to_owned()),
            has_effects: false,
            can_be_set: true,
            plan,
        }
    }

    /// Makes `expression` a variable of the type `type_name` with `values` that can be set.
    pub(crate) fn knows_settable(&self, expression: &str, type_name: &str, values: &[&str]) {
        self.change_text();
        self.reader.set_answer(expression, Ok(Self::settable(expression, type_name)));
        self.shell.fake_adapter.set_values(expression, values);
    }

    /// Makes the language accept every new value of `expression`, and has the debugger set it to `value`, whatever was typed.
    pub(crate) fn takes(&self, expression: &str, value: &str) {
        self.change_text();
        self.reader.set_setting_answer(expression, Ok(Self::setting(expression, value)));
    }

    /// Returns what the language says of a new value of `expression` that has the debugger set it to `value`.
    pub(crate) fn setting(expression: &str, value: &str) -> ReadExpressionOutcome {
        let new_value = EvaluationStep::Ask { parts: vec![EvaluationPart::Text(value.to_owned())], may_be_exception: false };
        let plan = EvaluationStep::Set { target: expression.to_owned(), value: Box::new(new_value) };
        ReadExpressionOutcome::Readable { symbol: ExpressionSymbol::Variable, type_name: Some("int".to_owned()), has_effects: false, can_be_set: true, plan }
    }

    /// Makes the language find every new value of `expression` wrong with `message`.
    pub(crate) fn finds_value_wrong(&self, expression: &str, message: &str) {
        self.change_text();
        let (start, end) = (Utf16Offset::new(0), Utf16Offset::new(1));
        let wrong = ReadExpressionOutcome::Wrong { message: message.to_owned(), code: "CS0103".to_owned(), start, end, is_in_value: true };
        self.reader.set_setting_answer(expression, Ok(wrong));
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

    /// Returns the states of the six windows.
    pub(crate) fn window_states(&self) -> Vec<Value> {
        [WATCH, SECOND_WATCH, "debug.watch-3", "debug.watch-4", LOCALS, AUTOS].map(|state| self.shell.state(state)).to_vec()
    }

    /// Returns the names in the rows of Watch 1.
    pub(crate) fn names(&self) -> Vec<String> {
        self.shell.names(WATCH)
    }
}

/// Presses `keys` and lets everything they start come to its end.
pub(crate) fn press_keys(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Types `text` and lets everything it starts come to its end.
pub(crate) fn type_text(window: &mut VisualTestContext, text: &str) {
    window.simulate_input(text);
    window.run_until_parked();
}
/// Runs `command` with `pairs` as an agent that has the permissions `names`, and returns what came of it.
pub(crate) fn run_as_agent(watched: &WatchShell, names: &[&'static str], command: &'static str, pairs: &[(&'static str, &str)]) -> CommandOutcome {
    run_shell_as_agent(&watched.shell, names, command, pairs)
}

/// Does what [`run_as_agent`] does in `shell`. The agent keeps the permissions for what goes on afterwards (MCPOPTIONS-041).
pub(crate) fn run_shell_as_agent(shell: &VariablesShell, names: &[&'static str], command: &'static str, pairs: &[(&'static str, &str)]) -> CommandOutcome {
    shell.context.update(|app| switch_mcp(app, true));
    shell.permit(names);
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(command), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
    shell.context.run_until_parked();
    outcome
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

/// Returns the text in the text box of the window with the state `state`, or `None` without a box.
pub(crate) fn box_in(watched: &WatchShell, state: &str) -> Option<String> {
    let shown = watched.shell.state(state);
    let text_box = shown.get("textBox").filter(|text_box| text_box.is_object())?;
    (text_box.get("column") == Some(&json!("value"))).then(|| text_in(text_box, "text"))
}

/// Returns what was set in `program`, in order.
pub(crate) fn set_in(program: &FakeDebuggedProgram) -> Vec<(String, String)> {
    let set = |request| if let AdapterRequest::SetExpression { expression, value, .. } = request { Some((expression, value)) } else { None };
    program.requests().into_iter().filter_map(set).collect()
}

/// Returns whether the question about a value that was not set is open, with its text.
pub(crate) fn question(watched: &WatchShell) -> Option<String> {
    let asked = watched.shell.state("shell.question");
    (asked.get("kind") == Some(&json!("variables.value-not-set"))).then(|| text_in(&asked, "question"))
}
