//! Hostile-input tests for the programs that Git runs while Rustide only reads the repository (specs/git/shared-behavior.md, GITBASE-103): what an agent has
//! written in the work tree could be what such a program does, so Rustide's own reading waits for a person. The program only writes a file into the temporary
//! folder around the repository and hands on what it gets.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::App;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_text::{TextEncoding, TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarks, CommandDispatcher, OpenSolutionSaves, RUN_PROGRAMS, SolutionState, StatusMessage};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    branches_support::{finish_all, load_branches, message_text, repository_with_two_branches},
    git_shell::{GitShell, PAUSE},
    untrusted_repository::{make_executable, marker_path, was_started},
};

/// An agent that was given no folder of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A command that names a script of the work tree.
const PROGRAM: &str = "sh tools/program.sh";

/// The setting that has Git run a program for each file that it compares.
const FILTER: &str = "filter.words.clean";

/// What the message bar and the status bar say while Rustide waits.
const WAITING: &str = "Rustide has not read the Git repository again, because an AI agent changed files and Git would run a program that lies among them. \
                       Refresh to go on.";

/// What an agent is told when its writing cannot be noted.
const NOT_NOTED: &str = "Rustide could not note that an AI agent changes files of this Git repository.";

/// What names the permission that an agent's refresh needs.
const NEEDS_RUN_PROGRAMS: &str = "needs the permission Run Programs";

/// Longer than the pause after a read, which is as long as the read took (GITBASE-013).
const LONG_PAUSE: Duration = Duration::from_secs(600);

/// Returns a repository with the branches `main` and `feature`, a script in its work tree, attributes that put the filter `words` to use for `a.txt`, and a
/// change in that file that Git finds only by comparing it. No filter is configured.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
fn repository_with_attributes() -> TestRepository {
    let repository = repository_with_two_branches();
    let script = format!("#!/bin/sh\ntouch '{}'\ncat\n", marker_path(&repository));
    fs::write(repository.path(".git/info/exclude"), "tools\n.gitattributes\n").expect("the folder is writable");
    repository.write(".gitattributes", "*.txt filter=words\n").expect("the folder is writable");
    repository.write("tools/program.sh", &script).expect("the folder is writable");
    make_executable(&repository.path("tools/program.sh"));
    repository
}

/// Has the configuration of `repository` hold `value` for `name`.
#[expect(clippy::expect_used, reason = "a setting that cannot be written must fail the test that needs it")]
fn configure(repository: &TestRepository, name: &str, value: &str) {
    repository.git(["config", name, value]).expect("git works");
}

/// Returns the private folder of the Rustides that work with `repository`.
fn private_folder(repository: &TestRepository) -> PathBuf {
    repository.root().join("Computer").join("Rustide")
}

/// Returns the names of the files with notes in the private folder of `repository`.
fn notes(repository: &TestRepository) -> Vec<PathBuf> {
    let mut folders = vec![private_folder(repository)];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("solution-folder.key") {
                found.push(path);
            }
        }
    }
    found
}

/// A Rustide with the installed Git, in which the solution of a repository is open.
struct Reading<'repository> {
    /// The repository.
    repository: &'repository TestRepository,
    /// The shell.
    shell: GitShell,
}

impl<'repository> Reading<'repository> {
    /// Opens the solution in the top folder of `repository`, in a Rustide without a private folder of its own.
    #[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
    fn start(repository: &'repository TestRepository) -> Self {
        let shell = GitShell::with_program(&repository.program()).expect("the service can be created");
        let mut reading = Self { repository, shell };
        reading.open(&repository.folder());
        reading
    }

    /// Opens the solution in `folder`, in a Rustide with the private folder of `repository`.
    #[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
    fn session(repository: &'repository TestRepository, folder: &Path) -> Self {
        let shell = GitShell::with_program(&repository.program()).expect("the service can be created");
        shell.context.update(|app| SolutionState::start(app, Some(private_folder(repository))));
        let mut reading = Self { repository, shell };
        reading.open(folder);
        reading
    }

    /// Opens the solution in `folder` and lets everything end that this starts.
    fn open(&mut self, folder: &Path) {
        self.shell.open_solution(folder);
        finish_all(&mut self.shell);
    }

    /// Has `origin` write `text` into the file `name` of the work tree, as replacing in files does it.
    ///
    /// # Errors
    ///
    /// Returns what whoever wants it is told.
    fn write(&self, origin: CommandOrigin, name: &str, text: &str) -> Result<(), String> {
        let saves = self.shell.context.update(|app: &mut App| CommandDispatcher::run_for(app, origin, OpenSolutionSaves::now));
        let written = saves.write(&self.repository.path(name), text, TextEncoding::Utf8).map_err(|error| error.to_string());
        self.shell.context.run_until_parked();
        written
    }

    /// Has an agent write the script anew, which does the same as before.
    ///
    /// # Errors
    ///
    /// Returns what the agent is told.
    fn write_program_as_the_agent(&self) -> Result<(), String> {
        let text = fs::read_to_string(self.repository.path("tools/program.sh")).unwrap_or_default();
        self.write(AGENT, "tools/program.sh", &format!("{text}# written by the agent\n"))
    }

    /// Gives Rustide a reason to read by itself, a change in `a.txt` and its window becoming active, lets it do so, and returns whether it waits for a person
    /// and whether Git has run the program.
    #[expect(clippy::expect_used, reason = "a repository that cannot be changed must fail the test that needs it")]
    fn look_again(&mut self) -> (bool, bool) {
        let _started_before = was_started(self.repository);
        let text = fs::read_to_string(self.repository.path("a.txt")).expect("the file is there");
        // Of the same length, so that Git has to compare the content.
        let changed = if text == text.to_uppercase() { text.to_lowercase() } else { text.to_uppercase() };
        self.repository.write("a.txt", &changed).expect("the folder is writable");
        self.shell.pass(LONG_PAUSE);
        self.shell.activate_window();
        self.shell.pass(PAUSE);
        self.end()
    }

    /// Lets everything end that has begun, and returns whether Rustide waits for a person and whether Git has run the program.
    fn end(&mut self) -> (bool, bool) {
        finish_all(&mut self.shell);
        (self.waits(), was_started(self.repository))
    }

    /// Returns whether `git.repository` says that Rustide waits for a person.
    fn waits(&self) -> bool {
        self.shell.repository().get("waitsForPerson") == Some(&json!(true))
    }

    /// Returns the text of the status bar.
    fn status_text(&self) -> String {
        self.shell.context.read(|app| StatusMessage::text(app).to_string())
    }
}

/// The answer of [`Reading::look_again`] when Rustide waits.
const WAITS: (bool, bool) = (true, false);

/// The answer of [`Reading::look_again`] when Rustide has read and the program has run.
const READS: (bool, bool) = (false, true);

/// Covers GITBASE-103, "What waits" and "What is said": after an agent has written the script, Rustide keeps what it read last, runs nothing and says why.
#[test]
fn window_activated_when_an_agent_wrote_the_program_of_a_filter_should_keep_the_old_state_and_say_why() {
    // Arrange
    let repository = repository_with_attributes();
    configure(&repository, FILTER, PROGRAM);
    let mut reading = Reading::start(&repository);
    let before = (reading.shell.repository(), reading.shell.changed_files(0, 10));
    let written = reading.write_program_as_the_agent();

    // Act
    let answer = reading.look_again();

    // Assert
    let after = (reading.shell.repository(), reading.shell.changed_files(0, 10));
    assert_eq!((written, answer), (Ok(()), WAITS));
    assert_eq!(["status", "isReading"].map(|name| after.0.get(name).cloned()), [Some(json!("ready")), Some(json!(false))]);
    assert_eq!((after.0.get("stateNumber"), &after.1), (before.0.get("stateNumber"), &before.1), "what was read last stays");
    assert_eq!((message_text(&reading.shell).as_str(), reading.status_text().as_str()), (WAITING, WAITING));
}

/// Covers GITBASE-103, "Which programs": the programs that reading can run make it wait when they name something in the work tree, and so does a configuration
/// file there. No other setting and no other command does.
#[test]
fn window_activated_when_an_agent_has_written_should_wait_only_for_programs_that_reading_can_run() {
    // Arrange
    let cases = [
        (FILTER, PROGRAM, true),
        ("filter.words.smudge", PROGRAM, true),
        ("filter.words.process", PROGRAM, true),
        ("filter.unused.clean", "sh tools/later.sh", true),
        ("gpg.program", "tools/program.sh", true),
        ("gpg.ssh.program", "tools/program.sh", true),
        ("include.path", "../tools/filters", true),
        ("include.path", "../tools/no-programs", false),
        (FILTER, "cat", false),
        ("core.fsmonitor", PROGRAM, false),
        ("core.editor", PROGRAM, false),
        ("core.sshCommand", PROGRAM, false),
        ("diff.words.textconv", PROGRAM, false),
        ("diff.external", PROGRAM, false),
        ("merge.words.driver", PROGRAM, false),
    ];

    // Act
    let answers = cases.map(|(name, value, expected)| {
        let repository = repository_with_attributes();
        repository.write("tools/filters", "[filter \"words\"]\n\tclean = cat\n").expect("the folder is writable");
        repository.write("tools/no-programs", "[user]\n\tname = Ada\n").expect("the folder is writable");
        configure(&repository, name, value);
        let mut reading = Reading::start(&repository);
        let written = reading.write(AGENT, "tools/other.txt", "text\n");
        let waits = reading.look_again().0;
        (name, value, written, waits, expected)
    });

    // Assert
    let others: Vec<_> = answers.iter().filter(|(_, _, written, waits, expected)| written.is_err() || waits != expected).collect();
    assert!(others.is_empty(), "each with its setting, whether the agent could write, whether Rustide waited and whether it should: {others:#?}");
}

/// Something that a test does before the program is configured; it returns whether it worked.
type Change = fn(&mut Reading<'_>) -> bool;

/// Has an agent without permissions, or a person, check out the branch `feature`, and returns whether that worked.
fn check_out(reading: &mut Reading<'_>, is_agent: bool) -> bool {
    load_branches(&mut reading.shell);
    let (command, arguments) = ("git.checkout-branch", [("branch", "feature")]);
    let _outcome = if is_agent { run_as_agent(&reading.shell, None, &[], command, &arguments) } else { reading.shell.run(command, &arguments) };
    finish_all(&mut reading.shell);
    reading.shell.repository().get("branch") == Some(&json!("feature"))
}

/// Has an agent without permissions stage a new file, and returns whether that worked.
fn stage_as_the_agent(reading: &mut Reading<'_>) -> bool {
    let is_written = reading.repository.write("new.txt", "new\n").is_ok();
    reading.shell.refresh();
    finish_all(&mut reading.shell);
    let _outcome = run_as_agent(&reading.shell, None, &[], "git.stage-all", &[]);
    finish_all(&mut reading.shell);
    is_written && reading.repository.git(["diff", "--cached", "--name-only"]).is_ok_and(|names| names == "new.txt")
}

/// Covers GITBASE-103, "When": any file that an agent writes counts, also by a Git operation and also before the program was configured. What a person does,
/// and an operation of an agent that changes no file, does not.
#[test]
fn window_activated_when_somebody_has_changed_files_should_wait_only_after_an_agent() {
    // Arrange
    let cases: [(&str, Change, (bool, bool)); 7] = [
        ("nothing", |_| true, READS),
        ("a person writes", |reading| reading.write(CommandOrigin::User, "tools/text", "text\n").is_ok(), READS),
        ("a person checks out", |reading| check_out(reading, false), READS),
        ("an agent stages", stage_as_the_agent, READS),
        ("an agent writes attributes", |reading| reading.write(AGENT, ".gitattributes", "*.txt filter=words\n\n").is_ok(), WAITS),
        ("an agent writes a text", |reading| reading.write(AGENT, "tools/text", "text\n").is_ok(), WAITS),
        ("an agent checks out", |reading| check_out(reading, true), WAITS),
    ];

    // Act
    let answers = cases.map(|(case, change, expected)| {
        let repository = repository_with_attributes();
        let mut reading = Reading::start(&repository);
        let has_worked = change(&mut reading);
        finish_all(&mut reading.shell);
        configure(&repository, FILTER, PROGRAM);
        (case, has_worked, reading.look_again(), expected)
    });
    let others: Vec<_> = answers.iter().filter(|(_, has_worked, answer, expected)| !has_worked || answer != expected).collect();
    // Assert
    assert!(others.is_empty(), "each with whether the change worked, whether Rustide waited and the program ran, and what should have been: {others:#?}");
}

/// Covers GITBASE-103, "When it ends": a person's Refresh and a person's operation read and end the waiting; a person's save and looking at the branches do
/// not. What an agent writes afterwards counts again.
#[test]
fn window_activated_when_a_person_has_gone_on_should_read_until_an_agent_writes_again() {
    for (command, goes_on) in [("git.refresh", true), ("git.stage-all", true), ("git.show-branch-picker", false), ("", false)] {
        // Arrange
        let repository = repository_with_attributes();
        configure(&repository, FILTER, PROGRAM);
        let mut reading = Reading::start(&repository);
        let written = reading.write_program_as_the_agent();
        let at_first = reading.look_again();

        // Act
        if command.is_empty() {
            reading.write(CommandOrigin::User, "tools/text", "text\n").expect("a person can write");
        } else {
            reading.shell.run(command, &[]);
        }
        let by_the_person = reading.end();
        let message = message_text(&reading.shell);
        let afterwards = reading.look_again();
        let written_again = reading.write_program_as_the_agent();
        let at_last = reading.look_again();

        // Assert
        let expected = if goes_on { READS } else { WAITS };
        assert_eq!((written, written_again), (Ok(()), Ok(())), "case: {command}");
        assert_eq!((at_first, by_the_person, afterwards), (WAITS, expected, expected), "case: {command}");
        assert_eq!(message == WAITING, !goes_on, "case: {command}: {message}");
        assert_eq!(at_last, WAITS, "case: {command}: the agent has written again");
    }
}

/// Covers GITBASE-103, "Agents": a refresh of an agent needs Run Programs while Rustide waits, and runs nothing also when Rustide has not looked yet. It needs
/// nothing without such a program.
#[test]
fn refresh_when_an_agent_wants_it_should_need_run_programs_while_rustide_waits() {
    // Arrange
    let repository = repository_with_attributes();
    let mut reading = Reading::start(&repository);
    let written = reading.write_program_as_the_agent();
    let without_program = run_as_agent(&reading.shell, None, &[], "git.refresh", &[]);
    let after_it = reading.end();
    configure(&repository, FILTER, PROGRAM);
    repository.write("a.txt", "MAIN\n").expect("the folder is writable");

    // Act
    let _not_known_yet = run_as_agent(&reading.shell, None, &[], "git.refresh", &[]);
    let after_the_first = reading.end();
    let refused = run_as_agent(&reading.shell, None, &[], "git.refresh", &[]);
    let after_the_second = reading.end();
    let allowed = run_as_agent(&reading.shell, None, &[RUN_PROGRAMS.name], "git.refresh", &[]);
    let after_the_third = reading.end();

    // Assert
    assert_eq!((written, without_program, after_it), (Ok(()), CommandOutcome::Completed, (false, false)));
    assert_eq!((after_the_first, after_the_second), (WAITS, WAITS));
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(NEEDS_RUN_PROGRAMS)), "{refused:?}");
    assert_eq!((allowed, after_the_third), (CommandOutcome::Completed, READS));
}

/// Covers GITBASE-103, "While Run Programs is on for agents, nothing waits".
#[test]
fn window_activated_when_run_programs_is_on_for_agents_should_read() {
    // Arrange
    let repository = repository_with_attributes();
    configure(&repository, FILTER, PROGRAM);
    let mut reading = Reading::start(&repository);
    reading.shell.switch_on(&[RUN_PROGRAMS.name]);
    let written = reading.write_program_as_the_agent();

    // Act
    let answer = reading.look_again();

    // Assert
    assert_eq!((written, answer), (Ok(()), READS));
}

/// Covers GITBASE-103, "What waits", for the marks in the editor margin: the text of the last commit goes through the filter that writes files, so it is not
/// read while Rustide waits, and is read again once a person has gone on.
#[test]
fn change_marks_when_an_agent_wrote_the_program_of_a_filter_should_not_run_it() {
    // Arrange
    let repository = repository_with_attributes();
    configure(&repository, "filter.words.smudge", PROGRAM);
    let mut reading = Reading::start(&repository);
    let written = reading.write_program_as_the_agent();
    let provider = reading.shell.context.read(ChangeMarks::provider).expect("the provider is registered");
    let (path, text) = (repository.path("a.txt"), TextSnapshot::new("changed\n", TextVersion::default()));
    let _started_before = was_started(&repository);

    // Act
    let _without_text = provider.change_marks(&path, &text);
    let has_run = was_started(&repository);
    reading.shell.refresh();
    finish_all(&mut reading.shell);
    let _with_text = provider.change_marks(&path, &text);
    let has_run_for_a_person = was_started(&repository);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!((has_run, has_run_for_a_person), (false, true), "before and after a person has gone on");
}

/// Covers GITBASE-103, "Later sessions": the first read of a later session waits, for every solution of the repository, until a person refreshes. It waits as
/// well when the notes cannot be read.
#[test]
fn open_solution_when_an_agent_wrote_in_an_earlier_session_should_wait_until_a_person_refreshed() {
    for is_damaged in [false, true] {
        // Arrange
        let repository = repository_with_attributes();
        repository.write("inner/text", "text\n").expect("the folder is writable");
        configure(&repository, FILTER, PROGRAM);
        let written = Reading::session(&repository, &repository.folder()).write_program_as_the_agent();
        let noted = notes(&repository);
        if is_damaged {
            for path in &noted {
                fs::write(path, "").expect("the notes can be damaged");
            }
        }
        repository.write("a.txt", "MAIN\n").expect("the folder is writable");
        let _started_before = was_started(&repository);

        // Act
        let inner = Reading::session(&repository, &repository.path("inner")).end();
        let mut later = Reading::session(&repository, &repository.folder());
        let at_first = later.end();
        let status = later.shell.repository().get("status").cloned();
        later.shell.refresh();
        let refreshed = later.end();
        drop(later);
        let afterwards = Reading::session(&repository, &repository.folder()).end();

        // Assert
        assert_eq!(written, Ok(()), "damaged: {is_damaged}");
        assert!(!noted.is_empty(), "damaged: {is_damaged}: nothing was noted in the private folder");
        assert_eq!((inner, at_first, status), (WAITS, WAITS, Some(json!("not-read"))), "damaged: {is_damaged}");
        assert_eq!((refreshed, afterwards), (READS, READS), "damaged: {is_damaged}: a person has gone on");
    }
}

/// Covers GITBASE-103, "A note is made only when such a program is configured": without one nothing is noted, and nothing is after a person's writing. When the
/// configuration takes in a file of the work tree, the agent could add a program to it, so that is noted.
#[test]
fn write_when_no_such_program_is_configured_should_note_nothing() {
    let cases = [
        (AGENT, FILTER, "cat", false),
        (AGENT, "core.editor", PROGRAM, false),
        (CommandOrigin::User, FILTER, PROGRAM, false),
        (AGENT, "include.path", "../tools/included", true),
        (AGENT, FILTER, PROGRAM, true),
    ];
    for (writer, name, value, expected) in cases {
        // Arrange
        let repository = repository_with_attributes();
        repository.write("tools/included", "[user]\n\tname = Ada\n").expect("the folder is writable");
        configure(&repository, name, value);
        let reading = Reading::session(&repository, &repository.folder());

        // Act
        let written = reading.write(writer, "tools/other", "text\n");

        // Assert
        let noted = notes(&repository);
        assert_eq!((written, !noted.is_empty()), (Ok(()), expected), "case: {name} = {value}, written by {writer:?}: {noted:?}");
    }
}

/// Covers GITBASE-103, "When it cannot be made, the agent's writing fails before it begins": only for an agent, and only when such a program is configured.
#[test]
fn write_when_it_cannot_be_noted_should_fail_only_for_an_agent_and_with_such_a_program() {
    for (writer, program, is_refused) in [(AGENT, "cat", false), (CommandOrigin::User, PROGRAM, false), (AGENT, PROGRAM, true)] {
        // Arrange
        let repository = repository_with_attributes();
        fs::write(repository.root().join("Computer"), "a file where the folder should be").expect("the file can be written");
        configure(&repository, FILTER, program);
        let reading = Reading::session(&repository, &repository.folder());

        // Act
        let written = reading.write(writer, "tools/other", "text\n");

        // Assert
        let case = format!("case: {program}, written by {writer:?}: {written:?}");
        assert_eq!(written.as_ref().is_err_and(|reason| reason.contains(NOT_NOTED)), is_refused, "{case}");
        assert_eq!((written.is_err(), repository.path("tools/other").exists()), (is_refused, !is_refused), "{case}");
    }
}

/// Returns the commands of Git, such as `status`, that were noted in the file at `trace`, in order of their names, and empties it.
#[expect(clippy::expect_used, reason = "a trace that cannot be read must fail the test that looks at it")]
fn traced_commands(trace: &Path) -> Vec<String> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    fs::write(trace, "").expect("the trace can be emptied");
    let events = text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    let names = events.filter(|event| event.get("event") == Some(&json!("cmd_name")));
    let mut commands: Vec<String> = names.filter_map(|event| Some(event.get("name")?.as_str()?.to_owned())).collect();
    commands.sort();
    commands
}

/// Covers GITBASE-103, "What it costs": as long as no agent has written anything, Rustide has Git run the same commands for reading by itself, whether or not
/// such a program is configured, and none that reads the configuration.
#[test]
fn window_activated_when_no_agent_has_written_should_look_up_nothing() {
    // Arrange
    let repository = repository_with_attributes();
    let trace = repository.root().join("trace");
    let program = repository.program().with_variable("GIT_TRACE2_EVENT", &trace);
    let shell = GitShell::with_program(&program).expect("the service can be created");
    let mut reading = Reading { repository: &repository, shell };
    reading.open(&repository.folder());
    reading.look_again();
    let _by_opening = traced_commands(&trace);

    // Act
    let without_program = reading.look_again();
    let commands_without = traced_commands(&trace);
    configure(&repository, FILTER, PROGRAM);
    let with_program = reading.look_again();
    let commands_with = traced_commands(&trace);

    // Assert
    assert_eq!((without_program, with_program), ((false, false), READS));
    assert!(!commands_without.is_empty(), "Git notes what it runs");
    assert_eq!(commands_with, commands_without, "the program made a difference");
    // Each read looks into the configuration once anyway, for the branches.
    let [reads, looks] = ["status", "config"].map(|name| commands_with.iter().filter(|command| *command == name).count());
    assert_eq!(looks, reads, "the configuration was looked up for each read once more: {commands_with:?}");
}
