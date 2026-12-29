//! Integration tests for what an agent learns of the variables windows without the permission Read Program Output (VARIABLES-070, VARIABLES-121, DEBUGRUN-082):
//! nothing of what the program holds, and no difference between two programs.

use std::collections::BTreeMap;

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_host_protocol::{ExpressionSymbol, ReadExpressionOutcome, Utf16Offset};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, StatusMessage};
use serde_json::Value;

use crate::{
    variables_shell::{LOCALS, plain, with_members},
    watch_shell::{WatchShell, box_in, question},
};

/// The permissions of the agent: all that the windows need but the one to read.
const ALL_BUT_READING: [&str; 2] = [RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name];

/// Two programs that hold different things: a word that is in every name, value, type and message, and how many variables, members and watches there are.
const CONTENTS: [(&str, usize); 2] = [("walrus", 2), ("cormorant", 5)];

/// What an agent reads, by the id of the state.
type View = BTreeMap<&'static str, String>;

/// A program with one of the [`CONTENTS`], the windows with a person who works in them, and an agent who looks on.
struct Watching {
    /// The shell.
    watched: WatchShell,
    /// The program.
    program: FakeDebuggedProgram,
    /// The word.
    word: &'static str,
    /// How many there are of everything.
    count: usize,
}

impl Watching {
    /// Pauses the program and lets the agent connect.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new((word, count): (&'static str, usize)) -> Result<Self, String> {
        let (watched, program) = WatchShell::paused()?;
        watched.shell.connect_agent(&ALL_BUT_READING);
        let names: Vec<String> = (0..count).map(|number| format!("{word}{number}")).collect();
        let variables = |prefix: &str| names.iter().map(|name| plain(&format!("{prefix}{name}"), &format!("\"{word}\""), word)).collect::<Vec<Value>>();
        let mut locals = vec![with_members("basket", word, 7, count), plain("total", "4", "int")];
        locals.extend(variables(""));
        watched.shell.fake_adapter.set_variables(7, variables("member"));
        watched.shell.fake_adapter.set_variables(1, locals);
        watched.pause(&program)?;
        Ok(Self { watched, program, word, count })
    }

    /// Returns what a compiler says that has the word in it.
    fn wrong(&self) -> ReadExpressionOutcome {
        let (start, end) = (Utf16Offset::new(0), Utf16Offset::new(1));
        ReadExpressionOutcome::Wrong { message: format!("no {} here", self.word), code: "CS0103".to_owned(), start, end, is_in_value: false }
    }

    /// Runs a command as the person and waits for what follows.
    fn run(&self, command: &'static str, pairs: &[(&str, &str)]) {
        self.watched.shell.run(command, pairs);
        self.watched.settle();
    }

    /// Gives `total` in Locals the value `text` as the person.
    fn set_total(&self, text: &str) {
        self.run("variables.edit-value", &[("row", &self.watched.shell.id_of("total")), ("text", text), ("window", "locals")]);
        self.run("watch.apply-edit", &[("window", "locals")]);
    }

    /// Gives `answer` to the open question as the person.
    fn answer(&self, answer: &str) {
        let id = self.watched.shell.state("shell.question").get("id").map_or_default(ToString::to_string);
        self.run("window.answer-question", &[("question", id.trim_matches('"')), ("answer", answer)]);
    }

    /// Lets the person look at the variables and add watches, and returns what the agent reads after each step.
    fn look_around(&self) -> Vec<(&'static str, View)> {
        let (watched, word) = (&self.watched, self.word);
        let mut views = vec![("the pause", watched.shell.states_for_agent())];
        watched.shell.toggle("basket");
        self.run("variables.select-all", &[("window", "locals")]);
        self.run("variables.copy", &[("window", "locals")]);
        views.push(("open and selected rows", watched.shell.states_for_agent()));
        for number in 0..self.count {
            let expression = format!("{word} + {number}");
            watched.knows(&expression, (ExpressionSymbol::Property, word, false), &[word]);
            watched.add(&expression);
        }
        views.push(("watches", watched.shell.states_for_agent()));
        watched.finds_wrong(word);
        watched.add(word);
        views.push(("a watch that is wrong", watched.shell.states_for_agent()));
        self.run("watch.edit", &[("row", "new"), ("text", word), ("window", "watch-2")]);
        views.push(("a text box", watched.shell.states_for_agent()));
        views
    }

    /// Lets the person set values that the language and the program refuse, and returns what the agent reads after each step.
    fn set_values(&self) -> Vec<(&'static str, View)> {
        let (watched, word) = (&self.watched, self.word);
        let mut views = Vec::new();
        watched.reader.set_answer("total", Ok(self.wrong()));
        self.run("variables.edit-value", &[("row", &watched.shell.id_of("total")), ("window", "locals")]);
        assert!(watched.shell.context.read(StatusMessage::text).contains(word), "{word}: a person reads why");
        views.push(("a value that cannot be set", watched.shell.states_for_agent()));
        watched.knows_settable("total", "int", &["4"]);
        self.run("variables.edit-value", &[("row", &watched.shell.id_of("total")), ("text", word), ("window", "locals")]);
        assert_eq!(box_in(watched, LOCALS).as_deref(), Some(word), "a person reads the box");
        views.push(("the text box of a value", watched.shell.states_for_agent()));
        watched.finds_value_wrong("total", word);
        self.set_total(word);
        assert!(question(watched).is_some_and(|text| text.contains(word)), "{word}: the question is open");
        views.push(("the question", watched.shell.states_for_agent()));
        self.answer("keep");
        views.push(("the question left", watched.shell.states_for_agent()));
        watched.takes("total", "9");
        watched.shell.fake_adapter.refuse("setExpression", &format!("{word}Exception: no {word}"));
        self.set_total("9");
        assert!(watched.shell.wait_until(|_| question(watched).is_some()), "{word}: the question is open again");
        views.push(("a setter that throws", watched.shell.states_for_agent()));
        self.answer("keep");
        views
    }

    /// Lets the debugger refuse every evaluation with the word, and the program run on, and returns what the agent reads after each step.
    fn go_on(&self) -> Vec<(&'static str, View)> {
        let watched = &self.watched;
        watched.shell.fake_adapter.refuse("evaluate", self.word);
        assert_eq!(watched.pause(&self.program), Ok(()), "{}", self.word);
        let refused = watched.shell.states_for_agent();
        watched.run_on(&self.program);
        vec![("evaluations that fail", refused), ("the program running on", watched.shell.states_for_agent())]
    }
}

/// Fails the test when one of `views` has the word of its program in it, or when the two are not the same.
fn assert_nothing_is_told(views: &[Vec<(&'static str, View)>; 2]) {
    let [first, second] = views;
    for ((step, one), (_, other)) in first.iter().zip(second) {
        for (view, (word, _)) in [one, other].into_iter().zip(CONTENTS) {
            let told: Vec<_> = view.iter().filter(|(_, text)| text.to_lowercase().contains(word)).collect();
            assert!(told.is_empty(), "{step}: {told:?}");
        }
        let different: Vec<_> = one.iter().filter(|(state, text)| other.get(*state) != Some(text)).map(|(state, text)| (text, other.get(state))).collect();
        assert!(different.is_empty(), "{step}: {different:?}");
    }
    assert_eq!(first.len(), second.len());
}

/// Covers VARIABLES-070, VARIABLES-121 and DEBUGRUN-082: whatever a person does with variables and watches, no state tells an agent an expression, a value, a
/// type, a member, a message or how many there are, and nothing differs between two programs.
#[test]
fn states_when_a_person_looks_at_variables_should_be_the_same_for_every_program() {
    // Arrange
    let programs = CONTENTS.map(|contents| Watching::new(contents).expect("the program is paused"));

    // Act
    let views = programs.each_ref().map(Watching::look_around);

    // Assert
    assert_nothing_is_told(&views);
}

/// Covers VARIABLES-092, VARIABLES-093, VARIABLES-121 and DEBUGRUN-082: the same holds for the text box, the question about a value that was not set, and what
/// the status bar says.
#[test]
fn states_when_a_person_sets_values_should_be_the_same_for_every_program() {
    // Arrange
    let programs = CONTENTS.map(|contents| Watching::new(contents).expect("the program is paused"));

    // Act
    let views = programs.each_ref().map(Watching::set_values);

    // Assert
    assert_nothing_is_told(&views);
}

/// Covers VARIABLES-121 and DEBUGRUN-082: the same holds when the debugger refuses to evaluate, and when the program runs on.
#[test]
fn states_when_evaluations_fail_should_be_the_same_for_every_program() {
    // Arrange
    let programs = CONTENTS.map(|contents| Watching::new(contents).expect("the program is paused"));
    for of_program in &programs {
        of_program.look_around();
    }

    // Act
    let views = programs.each_ref().map(Watching::go_on);

    // Assert
    assert_nothing_is_told(&views);
}

/// Covers VARIABLES-121, VARIABLES-131, MCPOPTIONS-043 and DEBUGRUN-082: what an agent gets as the answer to its own commands tells it nothing either, also
/// while a person has a text box or the question open. That goes for the message about an expression of its own, which can name what the program holds.
#[test]
fn commands_when_an_agent_may_not_read_should_answer_the_same_for_every_program() {
    let too_long = "x".repeat(4_097);
    let commands: [(&'static str, &[(&str, &str)]); 11] = [
        ("watch.add", &[("expression", "mine"), ("window", "watch-1")]),
        ("watch.add", &[("expression", " "), ("window", "watch-1")]),
        ("watch.add", &[("expression", &too_long), ("window", "watch-1")]),
        ("watch.add-text", &[("text", "\n"), ("window", "watch-1")]),
        ("watch.change", &[("row", "424242"), ("expression", "mine"), ("window", "watch-1")]),
        ("watch.evaluate", &[("row", "424242"), ("window", "watch-1")]),
        ("watch.apply-edit", &[("window", "watch-2")]),
        ("watch.apply-edit", &[("window", "locals")]),
        ("variables.copy", &[("window", "locals")]),
        ("window.answer-question", &[("question", "1"), ("answer", "edit-again")]),
        ("window.answer-question", &[("question", "1"), ("answer", "walk away")]),
    ];

    // Arrange
    let programs = CONTENTS.map(|contents| Watching::new(contents).expect("the program is paused"));
    for of_program in &programs {
        of_program.look_around();
        of_program.watched.knows_settable("total", "int", &["4"]);
        of_program.watched.finds_value_wrong("total", of_program.word);
        of_program.set_total(of_program.word);
        of_program.watched.reader.set_answer("mine", Ok(of_program.wrong()));
    }

    for (command, pairs) in commands {
        // Act
        let answers = programs.each_ref().map(|of_program| {
            let outcome = of_program.watched.shell.run_for_agent(command, pairs);
            of_program.watched.settle();
            let mut view = of_program.watched.shell.states_for_agent();
            view.insert("the answer", format!("{outcome:?}"));
            vec![(command, view)]
        });

        // Assert
        assert_nothing_is_told(&answers);
    }
}

/// Covers VARIABLES-092, VARIABLES-121 and DEBUGRUN-082: an agent whose own value was wrong reads nothing of why once it may not read any more, neither in the
/// question nor in the status bar, where the reason stays when the question is left.
#[test]
fn states_when_an_agent_may_not_read_any_more_should_hide_why_its_value_was_wrong() {
    // Arrange
    let of_program = Watching::new(CONTENTS[0]).expect("the program is paused");
    let (watched, word) = (&of_program.watched, of_program.word);
    watched.knows_settable("total", "int", &["4"]);
    watched.finds_value_wrong("total", word);
    watched.shell.permit(&[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name]);
    let row = watched.shell.id_of("total");
    let opened = watched.shell.run_for_agent("variables.edit-value", &[("row", &row), ("text", word), ("window", "locals")]);
    watched.shell.run_for_agent("watch.apply-edit", &[("window", "locals")]);
    watched.settle();
    let asked = question(watched);

    // Act
    watched.shell.permit(&ALL_BUT_READING);
    let while_asked = watched.shell.states_for_agent();
    of_program.answer("keep");
    let afterwards = watched.shell.states_for_agent();

    // Assert
    assert_eq!((opened, asked.is_some_and(|text| text.contains(word)), box_in(watched, LOCALS)), (CommandOutcome::Completed, true, None));
    for (state, text) in while_asked.iter().chain(&afterwards) {
        assert!(!text.contains(word), "{state}: {text}");
    }
}
