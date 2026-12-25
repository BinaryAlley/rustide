//! Tests for what an agent can do to the open solution and its documents by closing it, by opening another one and by answering the questions before that
//! (specs/shell/recent-solutions.md, RECENTSLN-010 and RECENTSLN-012; QUESTION-062; MCPOPTIONS-061, MCPOPTIONS-065 and MCPOPTIONS-066), written from the
//! specification by a session that knows no implementation.

use std::{collections::BTreeSet, fs, iter, path::PathBuf};

use gpui::App;
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, Evaluations, OPEN_SOLUTIONS,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{AgentChange, EvaluationWork, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::closing_solution::{AGENT, CLOSE, LOSE_CONTENTS, OPEN, SAVE_CHANGES, SAVE_OVER_CHANGES, Solutions, number, tabs};

/// The command that answers the open question.
const ANSWER: &str = "window.answer-question";

/// A solution in the folder of the open one, which an agent may therefore use.
const INNER: &str = "One/Inner";

/// What the user switches off while something of an agent waits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SwitchedOff {
    /// The permission Open Solutions.
    OpenSolutions,
    /// MCP itself.
    Mcp,
}

impl SwitchedOff {
    /// Everything that can be switched off.
    const ALL: [Self; 2] = [Self::OpenSolutions, Self::Mcp];

    /// Switches it off, as the user does in the options window.
    fn apply(self, app: &mut App) {
        match self {
            Self::OpenSolutions => switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name]),
            Self::Mcp => switch_mcp(app, false),
        }
    }

    /// Returns whether `text` says that this is why something did not run (MCPOPTIONS-043).
    fn is_reason_in(self, text: &str) -> bool {
        let reason = match self {
            Self::OpenSolutions => OPEN_SOLUTIONS.name,
            Self::Mcp => "MCP was switched off meanwhile",
        };
        text.contains("This did not run.") && text.contains(reason)
    }
}

/// Returns the shell with the solution "One" open and another one in its folder, for whose opening agents have every permission in the user's settings, so that
/// it is on for what a command leaves for later too.
///
/// # Errors
///
/// Returns why the solutions could not be written.
fn solutions_open_to_agents() -> Result<Solutions, String> {
    let solutions = Solutions::new()?;
    let inner = solutions.path(INNER);
    fs::create_dir_all(solutions.folder.path().join(INNER)).and_then(|()| fs::write(inner, "<Solution />")).map_err(|error| error.to_string())?;
    solutions.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name, DELETE_FILES.name]);
    });
    Ok(solutions)
}

/// Runs the command `id` with `pairs` for `origin` with what the user's settings allow, and leaves what it started for later.
fn start_for(solutions: &Solutions, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    solutions.shell.context.update(|app| CommandDispatcher::run_for(app, origin, run))
}

/// Does what [`start_for`] does and lets what the command started settle.
fn run_for(solutions: &Solutions, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let outcome = start_for(solutions, origin, id, pairs);
    solutions.shell.context.run_until_parked();
    outcome
}

/// Opens the solution `name` for `origin` as [`run_for`] does.
fn open_for(solutions: &Solutions, origin: CommandOrigin, name: &str) -> CommandOutcome {
    run_for(solutions, origin, OPEN, &[("path", &solutions.path(name).to_string_lossy())])
}

/// Gives `answer` to the open question for `origin` as [`run_for`] does.
fn answer_for(solutions: &Solutions, origin: CommandOrigin, answer: &str) -> CommandOutcome {
    run_for(solutions, origin, ANSWER, &[("question", &number(&solutions.shell)), ("answer", answer)])
}

/// Returns the name of the open solution, the number of open documents and whether a solution is being opened.
fn what_is_open(solutions: &Solutions) -> (Option<String>, usize, bool) {
    let is_loading = solutions.shell.context.read(|app| solutions.shell.solution.read(app).is_loading());
    (solutions.open_name(), tabs(&solutions.shell).len(), is_loading)
}

/// Returns what [`what_is_open`] returns while the solution "One" is open with `document_count` documents.
fn one_with(document_count: usize) -> (Option<String>, usize, bool) {
    (Some("One".to_owned()), document_count, false)
}

/// Returns whether `outcome` is a refusal that contains `reason`.
fn is_refused_for(outcome: &CommandOutcome, reason: &str) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains(reason))
}

/// Opens the document `One/a.txt` with unsaved changes and returns its path.
fn open_unsaved(solutions: &Solutions) -> PathBuf {
    let document = solutions.open_document("One/a.txt");
    solutions.shell.change(&document);
    document
}

/// Covers MCPOPTIONS-066 with RECENTSLN-010 and RECENTSLN-012: whether the projects of the next solution may be evaluated is decided before anything closes. An
/// agent opens another solution, and what it needs is switched off while Rustide looks at the disk. The solution and its documents stay, and it says why.
#[test]
fn open_project_solution_when_switched_off_while_the_disk_is_looked_at_should_close_nothing_and_say_why() {
    let mut wrong_reasons = Vec::new();
    for switched_off in SwitchedOff::ALL {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        solutions.open_document("One/a.txt");

        // Act
        let outcome = start_for(&solutions, AGENT, OPEN, &[("path", &solutions.path(INNER).to_string_lossy())]);
        solutions.shell.context.update(|app| switched_off.apply(app));
        solutions.shell.context.run_until_parked();

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{switched_off:?}: it was allowed when it was asked for: {outcome:?}");
        assert_eq!(what_is_open(&solutions), one_with(1), "{switched_off:?}");
        if !switched_off.is_reason_in(&solutions.shell.status()) {
            wrong_reasons.push(format!("{switched_off:?}: {}", solutions.shell.status()));
        }
    }
    assert!(wrong_reasons.is_empty(), "what the status bar says instead of the reason:\n{}", wrong_reasons.join("\n"));
}

/// Covers MCPOPTIONS-066 with QUESTION-062 and QUESTION-070: Open Solutions is switched off while the question about unsaved changes is open that an agent's
/// opening has caused. The agent's answer is refused and says why, the question stays, and nothing is closed, saved or lost.
#[test]
fn answer_question_when_opening_is_switched_off_while_it_is_open_should_refuse_the_agent_and_close_nothing() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        open_for(&solutions, AGENT, INNER);
        let asked = number(&solutions.shell);

        // Act
        solutions.shell.context.update(|app| SwitchedOff::OpenSolutions.apply(app));
        let outcome = answer_for(&solutions, AGENT, answer);

        // Assert
        assert!(is_refused_for(&outcome, OPEN_SOLUTIONS.name), "{answer}: {outcome:?}");
        assert_ne!(asked, "", "{answer}: there was a question");
        assert_eq!((number(&solutions.shell), what_is_open(&solutions)), (asked, one_with(1)), "{answer}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{answer}");
    }
}

/// Covers MCPOPTIONS-066 with RECENTSLN-010: what an agent needs is switched off after it has answered, while the files are being written or while Rustide
/// looks at the disk once more. Nothing closes, changes that were not written are still there, and the status bar says why.
#[test]
fn answer_question_when_switched_off_after_the_answer_of_an_agent_should_close_nothing_and_say_why() {
    let mut wrong_reasons = Vec::new();
    for switched_off in SwitchedOff::ALL {
        for answer in ["save", "dont-save"] {
            // Arrange
            let solutions = solutions_open_to_agents().expect("the solutions can be written");
            let document = open_unsaved(&solutions);
            open_for(&solutions, AGENT, INNER);
            let gate = solutions.shell.hold_saving(&document);

            // Act
            let outcome = start_for(&solutions, AGENT, ANSWER, &[("question", &number(&solutions.shell)), ("answer", answer)]);
            solutions.shell.context.update(|app| switched_off.apply(app));
            drop(gate);
            solutions.shell.context.run_until_parked();

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{switched_off:?}, {answer}: it was allowed when it was given");
            assert_eq!(what_is_open(&solutions), one_with(1), "{switched_off:?}, {answer}");
            let is_changed = solutions.shell.changes_and_saves(&document).map(|(is_changed, _)| is_changed);
            assert_eq!(is_changed, Some(answer != "save"), "{switched_off:?}, {answer}");
            if !switched_off.is_reason_in(&solutions.shell.status()) {
                wrong_reasons.push(format!("{switched_off:?}, {answer}: {}", solutions.shell.status()));
            }
        }
    }
    assert!(wrong_reasons.is_empty(), "what the status bar says instead of the reason:\n{}", wrong_reasons.join("\n"));
}

/// Lets an agent write a file that the build of the solution "One" reads.
fn write_build_file_as_an_agent(solutions: &Solutions) {
    let path = solutions.folder.path().join("One").join("Directory.Build.props");
    solutions.shell.context.update(|app| {
        CommandDispatcher::run_for(app, AGENT, |agent_app| drop(Evaluations::note_writing(agent_app, AgentChange::of_files([path]))));
    });
}

/// Returns whether Rustide waits for a person before it evaluates anything by itself (MCPOPTIONS-065).
fn is_waiting_for_a_person(solutions: &Solutions) -> bool {
    solutions.shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err())
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-065 with RECENTSLN-010: a person wants to open another solution after an agent has written a file that the build reads.
/// That accepts what the agent has written only when the other solution takes its place: not while the question is open, not when the person cancels it or the
/// one about a file that another program has changed, and not when the other solution cannot be read.
#[test]
fn open_project_solution_when_a_person_does_not_go_on_should_leave_what_an_agent_wrote_unaccepted() {
    for answers in [&["cancel"][..], &["save", "cancel"], &[]] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        solutions.shell.change_on_disk(&document, "theirs");
        if answers.is_empty() {
            fs::write(solutions.path("Two"), "<Solution").expect("the file can be written");
        }
        write_build_file_as_an_agent(&solutions);
        let mut waiting = vec![is_waiting_for_a_person(&solutions)];

        // Act
        open_for(&solutions, CommandOrigin::User, "Two");
        waiting.push(is_waiting_for_a_person(&solutions));
        for answer in answers {
            assert_eq!(answer_for(&solutions, CommandOrigin::User, answer), CommandOutcome::Completed, "{answers:?}: {answer}");
            waiting.push(is_waiting_for_a_person(&solutions));
        }

        // Assert
        assert_eq!(waiting, vec![true; answers.len() + 2], "{answers:?}");
        assert_eq!((number(&solutions.shell).as_str(), what_is_open(&solutions)), ("", one_with(1)), "{answers:?}");
    }
}

/// Covers MCPOPTIONS-061, "When it ends": once the person goes on and the other solution opens, what an agent has written before is accepted.
#[test]
fn open_project_solution_when_a_person_goes_on_should_accept_what_an_agent_wrote() {
    for answer in [None, Some("save"), Some("dont-save")] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        if answer.is_some() {
            open_unsaved(&solutions);
        }
        write_build_file_as_an_agent(&solutions);
        let before = is_waiting_for_a_person(&solutions);

        // Act
        open_for(&solutions, CommandOrigin::User, "Two");
        if let Some(given) = answer {
            answer_for(&solutions, CommandOrigin::User, given);
        }
        solutions.wait_for("Two");

        // Assert
        assert_eq!((before, is_waiting_for_a_person(&solutions)), (true, false), "{answer:?}");
    }
}

/// Covers RECENTSLN-012, "Closing and opening need Open Solutions, as ever": without it neither command asks or closes anything, whatever else is on.
#[test]
fn commands_when_an_agent_may_not_open_solutions_should_ask_and_close_nothing() {
    for (command, name) in [(CLOSE, None), (OPEN, Some(INNER))] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        let path = name.map(|name| solutions.path(name).to_string_lossy().into_owned());
        let arguments: Vec<(&str, &str)> = path.iter().map(|path| ("path", path.as_str())).collect();

        // Act
        let outcome = solutions.run_as_agent(&[DISCARD_UNSAVED_WORK, DELETE_FILES], command, &arguments);

        // Assert
        assert!(is_refused_for(&outcome, OPEN_SOLUTIONS.name), "{command}: {outcome:?}");
        assert_eq!((number(&solutions.shell).as_str(), what_is_open(&solutions)), ("", one_with(1)), "{command}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{command}");
    }
}

/// Covers QUESTION-062, "For an agent, the way out never needs one": an agent for whom everything is off cancels a person's question before the solution closes
/// or another one opens. Everything stays as it was.
#[test]
fn answer_question_when_an_agent_without_permissions_cancels_should_close_and_change_nothing() {
    for is_opening in [false, true] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        if is_opening {
            open_for(&solutions, CommandOrigin::User, "Two");
        } else {
            run_for(&solutions, CommandOrigin::User, CLOSE, &[]);
        }
        let was_asked = !number(&solutions.shell).is_empty();

        // Act
        let cancelled = solutions.answer_as_agent(&[], "cancel");

        // Assert
        assert_eq!((was_asked, cancelled), (true, CommandOutcome::Completed), "opening: {is_opening}");
        assert_eq!((number(&solutions.shell).as_str(), what_is_open(&solutions)), ("", one_with(1)), "opening: {is_opening}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "opening: {is_opening}");
    }
}

/// Covers RECENTSLN-012 with QUESTION-062, QUESTION-070 and OUTSIDE-102: the second question, about a file that another program has changed, is no way around
/// what opening needs. An agent that answers it for the person needs Open Solutions beside Delete Files, and must be allowed to use the other solution.
#[test]
fn answer_question_when_an_agent_answers_the_second_question_should_need_what_opening_needs() {
    let cases: [(&str, &[AgentPermission], &str); 2] = [
        (INNER, &[DELETE_FILES, DISCARD_UNSAVED_WORK], OPEN_SOLUTIONS.name),
        ("Two", &[DELETE_FILES, DISCARD_UNSAVED_WORK, OPEN_SOLUTIONS], "outside the folders"),
    ];
    for (name, permissions, reason) in cases {
        for answer in ["save-mine", "load"] {
            // Arrange
            let solutions = Solutions::new().expect("the solutions can be written");
            fs::create_dir_all(solutions.folder.path().join(INNER)).expect("the folder can be made");
            fs::write(solutions.path(INNER), "<Solution />").expect("the solution can be written");
            let document = open_unsaved(&solutions);
            solutions.shell.change_on_disk(&document, "theirs");
            open_for(&solutions, CommandOrigin::User, name);
            answer_for(&solutions, CommandOrigin::User, "save");
            let asked = (number(&solutions.shell), solutions.shell.state("shell.question")["kind"].clone());

            // Act
            let outcome = solutions.answer_as_agent(permissions, answer);

            // Assert
            assert!(is_refused_for(&outcome, reason), "{name}, {answer}: {outcome:?}");
            assert_eq!(asked.1, json!(SAVE_OVER_CHANGES), "{name}, {answer}");
            assert_eq!((number(&solutions.shell), what_is_open(&solutions)), (asked.0, one_with(1)), "{name}, {answer}: the question stays");
            assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{name}, {answer}");
        }
    }
}

/// Covers RECENTSLN-012 with MCPOPTIONS-054 and GITBASE-098: a document in a folder that is closed to agents is one that the agent may not use, also inside the
/// solution's folder. While it has unsaved changes, the agent closes nothing and is told which it is.
#[test]
fn commands_when_an_unsaved_document_is_in_a_closed_folder_should_fail_and_name_it() {
    for folder in [".git", ".rt"] {
        for (command, name) in [(CLOSE, None), (OPEN, Some(INNER))] {
            // Arrange
            let solutions = solutions_open_to_agents().expect("the solutions can be written");
            let document = solutions.open_document(&format!("One/{folder}/kept.txt"));
            solutions.shell.change(&document);
            let path = name.map(|name| solutions.path(name).to_string_lossy().into_owned());
            let arguments: Vec<(&str, &str)> = path.iter().map(|path| ("path", path.as_str())).collect();

            // Act
            let outcome = run_for(&solutions, AGENT, command, &arguments);

            // Assert
            assert!(is_refused_for(&outcome, "kept.txt"), "{folder}, {command}: {outcome:?}");
            assert_eq!((number(&solutions.shell).as_str(), what_is_open(&solutions)), ("", one_with(1)), "{folder}, {command}");
            assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{folder}, {command}");
        }
    }
}

/// Covers RECENTSLN-012 with MCPOPTIONS-059: a person is asked about a document outside the folders of an agent, and the agent answers. Whatever is on for it,
/// it can neither save that document nor throw its changes away, so nothing closes, and it is told why. The person can still close the solution.
#[test]
fn answer_question_when_an_unsaved_document_is_outside_should_leave_it_and_the_solution_and_tell_the_agent() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = solutions.open_document("c.txt");
        solutions.shell.change(&document);
        run_for(&solutions, CommandOrigin::User, CLOSE, &[]);
        let was_asked = !number(&solutions.shell).is_empty();

        // Act
        let outcome = answer_for(&solutions, AGENT, answer);
        let afterwards = (what_is_open(&solutions), solutions.shell.changes_and_saves(&document));
        let status = solutions.shell.status();
        if number(&solutions.shell).is_empty() {
            run_for(&solutions, CommandOrigin::User, CLOSE, &[]);
        }
        answer_for(&solutions, CommandOrigin::User, answer);

        // Assert
        let is_told = is_refused_for(&outcome, "outside the folders") || status.contains("outside the folders");
        assert!(was_asked, "{answer}");
        assert_eq!(afterwards, (one_with(1), Some((true, 0))), "{answer}: {outcome:?}, {status}");
        assert!(is_told, "{answer}: {outcome:?}, {status}");
        assert_eq!(what_is_open(&solutions), (None, 0, false), "{answer}: the person can close it");
    }
}

/// Covers RECENTSLN-012 with MCPOPTIONS-062: an agent opens a solution by a path of which only the disk shows that it leads outside its folders. That is looked
/// up before anything closes, so the open solution and its documents stay, with and without unsaved changes, and it is told why.
#[test]
fn open_project_solution_when_only_the_disk_shows_that_it_is_outside_should_close_nothing_for_an_agent() {
    for is_changed in [false, true] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let files = SolutionOnDisk::new();
        files.write("Outside/Sample.slnx", "<Solution />");
        let document = files.write("Shop/a.txt", "");
        files.link_folder("Shop/Linked", "Outside");
        solutions.shell.open_solution_in(&files.path("Shop")).expect("the solution can be written");
        solutions.shell.open(&document.to_string_lossy());
        if is_changed {
            solutions.shell.change(&document);
        }

        // Act
        let outcome = run_for(&solutions, AGENT, OPEN, &[("path", &files.path("Shop/Linked/Sample.slnx").to_string_lossy())]);

        // Assert
        let is_told = is_refused_for(&outcome, "outside the folders") || solutions.shell.status().contains("outside the folders");
        assert!(is_told, "changed: {is_changed}: {outcome:?}, {}", solutions.shell.status());
        assert_eq!(what_is_open(&solutions), (Some("Shop".to_owned()), 1, false), "changed: {is_changed}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((is_changed, 0)), "changed: {is_changed}");
    }
}

/// Lets a person run `command`, which closes the solution, opens the one in its folder, closes the active document or exits, and returns the number of the
/// question that it asks.
fn ask_a_person(solutions: &Solutions, command: &'static str) -> String {
    if command == OPEN {
        open_for(solutions, CommandOrigin::User, INNER);
    } else {
        run_for(solutions, CommandOrigin::User, command, &[]);
    }
    number(&solutions.shell)
}

/// Leaves agents exactly the permissions called `names` of those that [`solutions_open_to_agents`] switches on.
fn leave_only(solutions: &Solutions, names: &[&str]) {
    solutions.shell.context.update(|app| {
        switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name, DELETE_FILES.name]);
        switch_agent_permissions_on(app, names);
    });
}

/// Waits until what `command` was to do is done, and returns what is open then and what is expected.
fn wait_until_closed_by(solutions: &Solutions, command: &str) -> [(Option<String>, usize, bool); 2] {
    if command == OPEN {
        solutions.wait_for(INNER);
        return [what_is_open(solutions), (Some("Inner".to_owned()), 0, false)];
    }
    [what_is_open(solutions), (None, 0, false)]
}

/// Covers RECENTSLN-012 with QUESTION-062: a person closes the solution or opens another one, and an agent answers. Save and Don't Save both close the
/// solution, so without Open Solutions the answer is refused, whatever else is on. The question stays, and nothing is saved or closed.
#[test]
fn answer_question_when_an_agent_without_open_solutions_would_close_the_solution_should_refuse_and_leave_the_question() {
    for command in [CLOSE, OPEN] {
        for answer in ["save", "dont-save"] {
            // Arrange
            let solutions = solutions_open_to_agents().expect("the solutions can be written");
            let document = open_unsaved(&solutions);
            leave_only(&solutions, &[DISCARD_UNSAVED_WORK.name, DELETE_FILES.name]);
            let asked = ask_a_person(&solutions, command);

            // Act
            let outcome = answer_for(&solutions, AGENT, answer);

            // Assert
            assert_ne!(asked, "", "{command}, {answer}: the person is asked");
            assert!(is_refused_for(&outcome, OPEN_SOLUTIONS.name), "{command}, {answer}: {outcome:?}");
            assert_eq!((number(&solutions.shell), what_is_open(&solutions)), (asked, one_with(1)), "{command}, {answer}");
            assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{command}, {answer}");
        }
    }
}

/// Covers RECENTSLN-012, "needed beside what the answer needs by itself": with Open Solutions alone an agent still cannot throw a person's changes away.
#[test]
fn answer_question_when_an_agent_with_only_open_solutions_does_not_save_should_refuse_naming_discard_unsaved_work() {
    for command in [CLOSE, OPEN] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        leave_only(&solutions, &[OPEN_SOLUTIONS.name]);
        let asked = ask_a_person(&solutions, command);

        // Act
        let outcome = answer_for(&solutions, AGENT, "dont-save");

        // Assert
        assert!(is_refused_for(&outcome, DISCARD_UNSAVED_WORK.name), "{command}: {outcome:?}");
        assert_eq!((number(&solutions.shell), what_is_open(&solutions)), (asked, one_with(1)), "{command}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{command}");
    }
}

/// Covers RECENTSLN-012 with QUESTION-062: with exactly what the answer needs, an agent answers the person's question, and what the person wanted is done.
#[test]
fn answer_question_when_an_agent_has_what_closing_needs_should_do_what_the_person_wanted() {
    let cases: [(&str, &[&str]); 2] = [("save", &[OPEN_SOLUTIONS.name]), ("dont-save", &[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name])];
    for command in [CLOSE, OPEN] {
        for (answer, needed) in cases {
            // Arrange
            let solutions = solutions_open_to_agents().expect("the solutions can be written");
            let document = open_unsaved(&solutions);
            leave_only(&solutions, needed);
            let asked = ask_a_person(&solutions, command);

            // Act
            let outcome = answer_for(&solutions, AGENT, answer);

            // Assert
            assert_ne!(asked, "", "{command}, {answer}: the person is asked");
            assert_eq!(outcome, CommandOutcome::Completed, "{command}, {answer}");
            let [open, expected] = wait_until_closed_by(&solutions, command);
            assert_eq!((open, number(&solutions.shell).as_str()), (expected, ""), "{command}, {answer}");
            let is_saved = answer == "save";
            assert_eq!(solutions.shell.changes_and_saves(&document), Some((!is_saved, usize::from(is_saved))), "{command}, {answer}");
        }
    }
}

/// Covers RECENTSLN-012 with OUTSIDE-102: the answers to the second question, about a file that another program has changed, close the solution too. Without
/// Open Solutions they are refused and the question stays; with it the same answer to the same question is taken. After Save My Version the solution closes;
/// after Load from Disk that is not looked at, because the documents of this shell have no file to load.
#[test]
fn answer_question_when_the_second_answer_of_an_agent_closes_the_solution_should_need_open_solutions() {
    for command in [CLOSE, OPEN] {
        for (answer, needed) in [("save-mine", DELETE_FILES.name), ("load", DISCARD_UNSAVED_WORK.name)] {
            // Arrange
            let solutions = solutions_open_to_agents().expect("the solutions can be written");
            let document = open_unsaved(&solutions);
            solutions.shell.change_on_disk(&document, "theirs");
            let first = ask_a_person(&solutions, command);
            answer_for(&solutions, CommandOrigin::User, "save");
            let second = number(&solutions.shell);

            // Act
            leave_only(&solutions, &[needed]);
            let without = answer_for(&solutions, AGENT, answer);
            let afterwards = (number(&solutions.shell), what_is_open(&solutions), solutions.shell.changes_and_saves(&document));
            leave_only(&solutions, &[needed, OPEN_SOLUTIONS.name]);
            let with = answer_for(&solutions, AGENT, answer);

            // Assert
            assert!(!second.is_empty() && first != second, "{command}, {answer}: a second question comes");
            assert!(is_refused_for(&without, OPEN_SOLUTIONS.name), "{command}, {answer}: {without:?}");
            assert_eq!(afterwards, (second.clone(), one_with(1), Some((true, 0))), "{command}, {answer}");
            assert_eq!((with, number(&solutions.shell) == second), (CommandOutcome::Completed, false), "{command}, {answer}: the question was answered");
            if answer == "save-mine" {
                let [open, expected] = wait_until_closed_by(&solutions, command);
                assert_eq!(open, expected, "{command}, {answer}");
            }
        }
    }
}

/// Returns the answers of the open question as the state `shell.question` tells them: the identifier, the names of the permissions that it needs, and whether
/// an agent may give it now.
fn answers(solutions: &Solutions) -> Vec<(String, BTreeSet<String>, bool)> {
    let state = solutions.shell.state("shell.question");
    let told = |answer: &Value| {
        let permissions = answer.get("permissions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        (answer.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(), permissions, answer.get("canAgentGive") == Some(&json!(true)))
    };
    state.get("answers").and_then(Value::as_array).into_iter().flatten().map(told).collect()
}

/// Covers RECENTSLN-012 with RECENTSLN-009, QUESTION-060 and OUTSIDE-103: before the solution closes, both questions list Open Solutions at every answer that
/// goes on and nothing at Cancel, and an answer can be given by an agent when all that it lists is on. The questions before exiting list Exit Rustide in its
/// place, also while a solution is open, and those before a document closes neither.
#[test]
fn read_question_when_something_closes_should_list_what_each_answer_needs_and_whether_an_agent_may_give_it() {
    let cases = [
        ("file.exit", Some(EXIT_RUSTIDE.name), ["documents.save-changes-before-exit", "documents.save-over-changes-before-exit"]),
        ("window.close-document", None, ["documents.save-changes", "documents.save-over-changes"]),
        (CLOSE, Some(OPEN_SOLUTIONS.name), [SAVE_CHANGES, SAVE_OVER_CHANGES]),
        (OPEN, Some(OPEN_SOLUTIONS.name), [SAVE_CHANGES, SAVE_OVER_CHANGES]),
    ];
    for (command, closing_needs, [first_kind, second_kind]) in cases {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        solutions.shell.change_on_disk(&document, "theirs");
        ask_a_person(&solutions, command);
        let questions = [
            (first_kind, [("save", None), ("dont-save", Some(DISCARD_UNSAVED_WORK.name))]),
            (second_kind, [("save-mine", Some(DELETE_FILES.name)), ("load", Some(DISCARD_UNSAVED_WORK.name))]),
        ];

        for (kind, going_on) in questions {
            for names_on in [&[][..], &[OPEN_SOLUTIONS.name], &[DISCARD_UNSAVED_WORK.name, DELETE_FILES.name, OPEN_SOLUTIONS.name]] {
                // Act
                leave_only(&solutions, names_on);
                let told = (solutions.shell.state("shell.question")["kind"].clone(), answers(&solutions));

                // Assert
                let expected_of = |id: &str, own: Option<&str>, closing: Option<&str>| {
                    let needed: BTreeSet<String> = own.into_iter().chain(closing).map(str::to_owned).collect();
                    let can_be_given = needed.iter().all(|name| names_on.contains(&name.as_str()));
                    (id.to_owned(), needed, can_be_given)
                };
                let mut expected: Vec<_> = going_on.iter().map(|(id, own)| expected_of(id, *own, closing_needs)).collect();
                expected.push(expected_of("cancel", None, None));
                assert_eq!(told, (json!(kind), expected), "{command}, on: {names_on:?}");
            }
            answer_for(&solutions, CommandOrigin::User, "save");
        }
    }
}

/// Covers RECENTSLN-012 with MEMPROF-142 and QUESTION-060: the question about what a document keeps nowhere else is of a kind of its own before the solution
/// closes or another one opens. "Close" lists Open Solutions there beside Delete Files, so that an agent is told that it can give the answer only when it can.
/// Before an exit it lists Exit Rustide in its place, and before a document closes only Delete Files. Cancel needs nothing.
#[test]
fn read_question_when_contents_would_be_lost_should_list_what_closing_needs_and_whether_an_agent_may_give_it() {
    for (command, closing_needs, kind) in [
        (CLOSE, Some(OPEN_SOLUTIONS.name), LOSE_CONTENTS),
        (OPEN, Some(OPEN_SOLUTIONS.name), LOSE_CONTENTS),
        ("file.exit", Some(EXIT_RUSTIDE.name), "documents.lose-contents-before-exit"),
        ("window.close-document", None, "documents.lose-contents"),
    ] {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        solutions.open_view("heap", |view| (view.is_file, view.loss_on_closing) = (true, Some("2 snapshots")));
        ask_a_person(&solutions, command);
        let needed: BTreeSet<String> = iter::once(DELETE_FILES.name).chain(closing_needs).map(str::to_owned).collect();

        for names_on in [&[][..], &[DELETE_FILES.name], &[OPEN_SOLUTIONS.name], &[DELETE_FILES.name, OPEN_SOLUTIONS.name]] {
            // Act
            leave_only(&solutions, names_on);
            let told = (solutions.shell.state("shell.question")["kind"].clone(), answers(&solutions));

            // Assert
            let can_close = needed.iter().all(|name| names_on.contains(&name.as_str()));
            let expected = vec![("close".to_owned(), needed.clone(), can_close), ("cancel".to_owned(), BTreeSet::new(), true)];
            assert_eq!(told, (json!(kind), expected), "{command}, on: {names_on:?}");
        }
    }
}

/// Covers RECENTSLN-012 with MCPOPTIONS-066: an agent answers the person's question before Close Solution, and Open Solutions or MCP is switched off while the
/// files are being written. What was written stays written, nothing closes, and the status bar says why.
#[test]
fn answer_question_when_switched_off_while_files_are_written_before_closing_should_close_nothing_and_say_why() {
    let mut wrong_reasons = Vec::new();
    for switched_off in SwitchedOff::ALL {
        // Arrange
        let solutions = solutions_open_to_agents().expect("the solutions can be written");
        let document = open_unsaved(&solutions);
        let asked = ask_a_person(&solutions, CLOSE);
        let gate = solutions.shell.hold_saving(&document);

        // Act
        let outcome = start_for(&solutions, AGENT, ANSWER, &[("question", &asked), ("answer", "save")]);
        solutions.shell.context.update(|app| switched_off.apply(app));
        drop(gate);
        solutions.shell.context.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{switched_off:?}: it was allowed when it was given");
        assert_eq!((number(&solutions.shell).as_str(), what_is_open(&solutions)), ("", one_with(1)), "{switched_off:?}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((false, 1)), "{switched_off:?}");
        if !switched_off.is_reason_in(&solutions.shell.status()) {
            wrong_reasons.push(format!("{switched_off:?}: {}", solutions.shell.status()));
        }
    }
    assert!(wrong_reasons.is_empty(), "what the status bar says instead of the reason:\n{}", wrong_reasons.join("\n"));
}

/// Covers RECENTSLN-012, "stay as they are": an agent saves and closes a single document at a person's question without any permission, while the solution is
/// open. The solution stays.
#[test]
fn answer_question_when_an_agent_without_permissions_saves_before_a_document_closes_should_close_only_the_document() {
    // Arrange
    let solutions = solutions_open_to_agents().expect("the solutions can be written");
    let document = open_unsaved(&solutions);
    leave_only(&solutions, &[]);
    let asked = ask_a_person(&solutions, "window.close-document");

    // Act
    let outcome = answer_for(&solutions, AGENT, "save");

    // Assert
    assert_ne!(asked, "", "the person is asked");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(what_is_open(&solutions), one_with(0));
    assert_eq!(solutions.shell.changes_and_saves(&document), Some((false, 1)));
}
