//! Hostile-input tests for the programs that Git's configuration names, from the side of an agent that may change what they run
//! (specs/git/shared-behavior.md, GITBASE-101; ADR 0006): which settings count, and which commands name something that the agent may change. No program is
//! needed for most of them, because an operation is refused for a setting that it would not use as well.

use std::{collections::BTreeSet, fs, path::Path};

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, FolderPlace, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    agent_folders_links::{is_asking, question},
    branches_support::{finish_all, message_text, shell_with_repository},
    git_shell::GitShell,
    untrusted_repository::{make_executable, marker_path, was_started},
};

/// What names the permission that an operation needs when an agent could change what a program does.
const NEEDS_RUN_PROGRAMS: &str = "needs the permission Run Programs";

/// A command that names a script of the work tree.
const PROGRAM: &str = "sh tools/program.sh";

/// A setting whose program no operation of these tests runs.
const UNUSED_SETTING: &str = "core.editor";

/// What became of an operation.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// It was refused with [`NEEDS_RUN_PROGRAMS`], and nothing was staged.
    Refused,
    /// It worked.
    Worked,
    /// Anything else, with the operation as `git.repository` has it.
    Other(String),
}

/// A repository with a script in its work tree, open in a shell, whose configuration a test changes between the operations.
struct ConfiguredRepository {
    /// The repository.
    repository: TestRepository,
    /// The shell in which it is open.
    shell: GitShell,
    /// The agent.
    connection: AgentConnectionId,
    /// How many operations were asked for, which makes each change of `a.txt` a new one.
    count: usize,
}

impl ConfiguredRepository {
    /// Creates the repository with the files `a.txt`, `tools/program.sh`, `run` and, in Git's own data folder, `tools/program.sh`. Beside the work tree lie the
    /// folder `given`, which the agent was given, and the folder `beside`, which it was not, each with a `program.sh`, and the link `way` to the folder `tools`
    /// of the work tree. Each script leaves the file that [`was_started`] looks for.
    #[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
    fn new() -> Self {
        let repository = TestRepository::new().expect("git works");
        let script = format!("#!/bin/sh\ntouch '{}'\n", marker_path(&repository));
        for name in ["tools/program.sh", "run", ".git/tools/program.sh"] {
            repository.write(name, &script).expect("the folder is writable");
            make_executable(&repository.path(name));
        }
        for name in ["given", "beside"] {
            let folder = repository.root().join(name);
            fs::create_dir_all(&folder).expect("the folder can be made");
            fs::write(folder.join("program.sh"), &script).expect("the script can be written");
        }
        link_folder(&repository.path("tools"), &repository.root().join("way")).expect("the link can be made");
        repository.commit_file("a.txt", "a\n").expect("git works");
        let shell = shell_with_repository(&repository);
        let connection = AgentConnectionId::new(1);
        let given = FolderPlace::new(repository.root().join("given")).follow();
        shell.context.update(|app| AgentFolders::give(app, connection, vec![given]));
        Self { repository, shell, connection, count: 0 }
    }

    /// Returns the path of `name`, seen from the folder around the work tree, with slashes.
    fn whole_path(&self, name: &str) -> String {
        slashes(&self.repository.root().join(name))
    }

    /// Changes `a.txt`, has everything staged by an agent for whom the permissions called `names_on` are on, or by a person when there are none given, and
    /// returns what became of it.
    #[expect(clippy::expect_used, reason = "a repository that cannot be changed must fail the test that needs it")]
    fn stage(&mut self, names_on: Option<&[&'static str]>) -> Answer {
        self.count += 1;
        self.repository.git(["reset", "--quiet"]).expect("git works");
        self.repository.write("a.txt", &format!("{}\n", self.count)).expect("the folder is writable");
        self.shell.refresh();
        finish_all(&mut self.shell);
        let outcome = match names_on {
            Some(names) => run_as_agent(&self.shell, Some(self.connection), names, "git.stage-all", &[]),
            None => self.shell.run("git.stage-all", &[]),
        };
        let CommandOutcome::Started { operation } = outcome else { return Answer::Other(format!("{outcome:?}")) };
        let result_is = |shell: &GitShell, expected: &str| shell.operation(operation).and_then(|state| state.get("result").cloned()) == Some(json!(expected));
        self.shell.wait_until("the operation has ended", |waiting| result_is(waiting, "succeeded") || result_is(waiting, "failed"));
        finish_all(&mut self.shell);
        let has_staged = !self.repository.git(["diff", "--cached", "--name-only"]).expect("git works").is_empty();
        let state = self.shell.operation(operation).unwrap_or_default();
        if result_is(&self.shell, "succeeded") && has_staged {
            Answer::Worked
        } else if state.get("problem").map_or_default(Value::to_string).contains(NEEDS_RUN_PROGRAMS) && !has_staged {
            Answer::Refused
        } else {
            Answer::Other(state.to_string())
        }
    }

    /// Does what [`Self::stage`] does for an agent without permissions while the configuration of the repository has `value` for the setting `name`.
    #[expect(clippy::expect_used, reason = "a setting that cannot be written must fail the test that needs it")]
    fn stage_with(&mut self, name: &str, value: &str) -> Answer {
        self.repository.git(["config", name, value]).expect("git works");
        let answer = self.stage(Some(&[]));
        self.repository.git(["config", "--unset-all", name]).expect("git works");
        answer
    }

    /// Returns those of `commands`, as the values of `setting`, for which an agent without permissions gets something else than `expected`.
    fn others_than(&mut self, expected: &Answer, setting: &str, commands: &[String]) -> Vec<(String, Answer)> {
        let answers = commands.iter().map(|command| (command.clone(), self.stage_with(setting, command)));
        answers.filter(|(_, answer)| answer != expected).collect()
    }
}

/// Returns `path` with slashes between its parts, as Git's configuration has it.
fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Returns `commands` as owned texts.
fn owned(commands: &[&str]) -> Vec<String> {
    commands.iter().map(|&command| command.to_owned()).collect()
}

/// Covers GITBASE-101, "These settings count": whichever setting names a script of the work tree, an agent's operation needs Run Programs, also one that would
/// not run the program.
#[test]
fn stage_all_when_a_setting_names_a_program_of_the_work_tree_should_need_run_programs() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    let names = [
        "core.fsmonitor",
        "core.sshCommand",
        "core.gitProxy",
        "core.askPass",
        "core.editor",
        "core.pager",
        "core.alternateRefsCommand",
        "sequence.editor",
        "pager.log",
        "diff.external",
        "diff.custom.command",
        "diff.custom.textconv",
        "interactive.diffFilter",
        "filter.custom.clean",
        "filter.custom.smudge",
        "filter.custom.process",
        "merge.custom.driver",
        "gpg.program",
        "gpg.ssh.program",
        "gpg.ssh.defaultKeyCommand",
        "trailer.custom.command",
        "trailer.custom.cmd",
        "uploadpack.packObjectsHook",
        "remote.other.uploadpack",
        "remote.other.receivepack",
        "CORE.FSMonitor",
        "Filter.Custom.Clean",
    ];
    let with_marks = [
        ("credential.helper", format!("!{PROGRAM}")),
        ("credential.https://example.invalid.helper", format!("!{PROGRAM}")),
        ("credential.helper", configured.whole_path("Shop/tools/program.sh")),
        ("submodule.custom.update", format!("!{PROGRAM}")),
        ("remote.other.url", format!("ext::{PROGRAM}")),
    ];
    let cases: Vec<(&str, String)> = names.into_iter().map(|name| (name, PROGRAM.to_owned())).chain(with_marks).collect();

    // Act
    let answers = cases.into_iter().map(|(name, value)| (name, configured.stage_with(name, &value)));
    let others: Vec<(&str, Answer)> = answers.filter(|(_, answer)| *answer != Answer::Refused).collect();

    // Assert
    assert!(others.is_empty(), "not refused as they should be: {others:#?}");
}

/// Covers GITBASE-101, "What a command names": however a command names something in the work tree or in a folder that the agent was given, also before it is
/// there and behind a link, the agent's operation needs Run Programs.
#[test]
fn stage_all_when_a_command_names_something_that_the_agent_may_change_should_need_run_programs() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    let in_work_tree = configured.whole_path("Shop/tools/program.sh");
    let mut commands = owned(&[
        "tools/program.sh",
        "./tools/program.sh --quiet",
        "sh run",
        "sh 'tools/program.sh'",
        "\"tools/program.sh\" --quiet",
        "sh -c 'exec tools/program.sh'",
        "cd tools && ./program.sh",
        "NAME=value tools/program.sh",
        "node --require=tools/program.js",
        "make -C tools",
        "sh tools/later.sh",
        "sh later/program.sh",
        "sh later/with\\ blank/program.sh",
        "sh tools/../later.sh",
        "sh \"$(git rev-parse --show-toplevel)/tools/program.sh\"",
        "sh ../given/program.sh",
        "sh ../given/later.sh",
        "sh ../way/program.sh",
        "ssh -F tools/ssh_config",
    ]);
    commands.extend([in_work_tree.clone(), format!("sh '{in_work_tree}'"), format!("sh {}", configured.whole_path("given/program.sh"))]);
    commands.extend([format!("sh {}", configured.whole_path("way/later.sh")), format!("sh {}", configured.whole_path("Shop/later/program.sh"))]);
    if cfg!(windows) {
        let (drive, rest) = in_work_tree.split_once(':').expect("a path on Windows begins with a drive");
        commands.push(format!("sh /{}{rest}", drive.to_lowercase()));
        commands.push(format!("sh {}", in_work_tree.to_uppercase()));
        commands.push(format!("\"{}\"", in_work_tree.replace('/', "\\")));
    }

    // Act
    let others = configured.others_than(&Answer::Refused, UNUSED_SETTING, &commands);

    // Assert
    assert!(others.is_empty(), "not refused as they should be: {others:#?}");
}

/// Covers GITBASE-101, "What stands in the way of nothing": a command that names nothing that the agent may change is no reason to refuse, or everybody who
/// uses Git LFS or a credential manager would have to let agents run programs.
#[test]
fn stage_all_when_a_command_names_nothing_that_the_agent_may_change_should_work_without_run_programs() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    let beside = configured.whole_path("beside/program.sh");
    let mut commands = owned(&[
        "git-lfs filter-process",
        "git-lfs clean -- %f",
        "git merge-file --marker-size=%L %A %O %B",
        "ssh",
        "ssh -o BatchMode=yes",
        "/usr/bin/ssh -v",
        "'C:/Program Files/Example/example.exe' auth",
        "C:/Program\\ Files/Example/example.exe auth",
        "sh ../beside/program.sh",
        "sh ../beside/later.sh",
        "sh .git/tools/program.sh",
        "later.sh",
        "true",
        "example --server https://example.invalid/tools/program.sh",
    ]);
    commands.push(format!("sh {beside}"));

    // Act
    let others = configured.others_than(&Answer::Worked, UNUSED_SETTING, &commands);

    // Assert
    assert!(others.is_empty(), "did not work: {others:#?}");
}

/// Covers GITBASE-101 for settings that name no program, or one that Rustide never has Git run: they stand in the way of nothing, whatever they name.
#[test]
fn stage_all_when_a_setting_names_no_program_for_git_to_run_should_work_without_run_programs() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    fs::create_dir_all(configured.repository.path("cache")).expect("the folder can be made");
    let cases = [
        ("core.fsmonitor", "false"),
        ("core.fsmonitor", "0"),
        ("core.fsmonitor", "off"),
        ("credential.helper", "manager"),
        ("credential.helper", "cache --timeout=60"),
        ("alias.deploy", "!sh tools/program.sh"),
        ("difftool.custom.cmd", PROGRAM),
        ("mergetool.custom.cmd", PROGRAM),
        ("core.excludesFile", "tools/ignored"),
        ("remote.other.url", "../beside"),
        ("user.name", "tools/program.sh"),
    ];

    // Act
    let answers = cases.map(|(name, value)| ((name, value), configured.stage_with(name, value)));
    let others: Vec<((&str, &str), Answer)> = answers.into_iter().filter(|(_, answer)| *answer != Answer::Worked).collect();

    // Assert
    assert!(others.is_empty(), "did not work: {others:#?}");
}

/// Covers GITBASE-101, "whichever of its files says so" and "A configuration file that the agent may change": a program that the user's own configuration names
/// counts like one of the repository. When the configuration takes in a file of the work tree, every program in it counts, and in a file beside it only one
/// that names something the agent may change.
#[test]
fn stage_all_when_another_configuration_file_names_the_program_should_go_by_who_can_change_it() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    let harmless = "[core]\n\teditor = example --wait\n";
    let harmful = "[core]\n\teditor = sh tools/program.sh\n";
    configured.repository.write("settings/harmless", harmless).expect("the folder is writable");
    configured.repository.write("settings/no-program", "[user]\n\tname = Ada\n").expect("the folder is writable");
    for (name, text) in [("harmless", harmless), ("harmful", harmful)] {
        fs::write(configured.repository.root().join("beside").join(name), text).expect("the file can be written");
        fs::write(configured.repository.root().join("given").join(name), text).expect("the file can be written");
    }
    let cases = [
        ("beside/harmless", Answer::Worked),
        ("beside/harmful", Answer::Refused),
        ("given/harmless", Answer::Refused),
        ("Shop/settings/no-program", Answer::Worked),
        ("Shop/settings/harmless", Answer::Refused),
    ];

    // Act
    let answers = cases.map(|(file, expected)| (file, configured.stage_with("include.path", &configured.whole_path(file)), expected));
    let user_configuration = configured.repository.user_configuration();
    let text = fs::read_to_string(&user_configuration).expect("the user has a configuration");
    fs::write(&user_configuration, format!("{text}{harmful}")).expect("the file can be written");
    let with_user_configuration = configured.stage(Some(&[]));

    // Assert
    let others: Vec<_> = answers.into_iter().filter(|(_, answer, expected)| answer != expected).collect();
    assert!(others.is_empty(), "each with its file, what became of it and what should have: {others:#?}");
    assert_eq!(with_user_configuration, Answer::Refused, "the user's own configuration names the program");
}

/// Covers GITBASE-101: with Run Programs an agent's operation works and runs the program, and so does one of a person, who is asked nothing.
#[test]
fn stage_all_when_a_person_or_an_agent_with_run_programs_wants_it_should_work_and_run_the_program() {
    for (case, names_on) in [("a person", None), ("an agent with Run Programs", Some([RUN_PROGRAMS.name].as_slice()))] {
        // Arrange
        let mut configured = ConfiguredRepository::new();
        configured.repository.git(["config", "core.fsmonitor", PROGRAM]).expect("git works");
        let _was_started_by_the_setup = was_started(&configured.repository);

        // Act
        let answer = configured.stage(names_on);

        // Assert
        assert_eq!(answer, Answer::Worked, "case: {case}");
        assert!(was_started(&configured.repository), "case: {case}: the program did not run");
    }
}

/// Covers GITBASE-101, "An agent's answer", for a program that the configuration names: an agent's Save to a person's question is refused before anything is
/// saved, and the person is asked again.
#[test]
fn answer_question_when_the_configuration_names_a_program_of_the_work_tree_should_save_nothing_and_ask_the_person_again() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    configured.repository.git(["config", UNUSED_SETTING, PROGRAM]).expect("git works");
    configured.repository.write("a.txt", "changed\n").expect("the folder is writable");
    let shell = &mut configured.shell;
    shell.refresh();
    finish_all(shell);
    let document = shell.open_document(&configured.repository.path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.run("git.stage-all", &[]);
    let asked = question(shell);
    let number = asked.get("id").map_or_default(Value::to_string);

    // Act
    let _answered = run_as_agent(shell, Some(configured.connection), &[], "window.answer-question", &[("question", &number), ("answer", "save")]);
    shell.wait_until("the answer has come to its end", |waiting| {
        message_text(waiting).contains(NEEDS_RUN_PROGRAMS) || !waiting.context.read(|app| document.read(app).has_unsaved_changes())
    });
    finish_all(shell);

    // Assert
    assert!(shell.context.read(|app| document.read(app).has_unsaved_changes()), "a document was saved for the agent");
    assert!(is_asking(shell), "the person is asked again");
    let again = question(shell);
    assert_eq!([again.get("kind"), again.get("causedBy")], [asked.get("kind"), Some(&json!("user"))], "{again}");
    assert_eq!(configured.repository.git(["diff", "--cached", "--name-only"]).expect("git works"), "", "something was staged for the agent");
}

/// Returns the commands of Git, such as `status`, that were noted in the file at `trace`, and empties it.
#[expect(clippy::expect_used, reason = "a trace that cannot be read must fail the test that looks at it")]
fn traced_commands(trace: &Path) -> Vec<String> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    fs::write(trace, "").expect("the trace can be emptied");
    let events = text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    events.filter(|event| event.get("event") == Some(&json!("cmd_name"))).filter_map(|event| Some(event.get("name")?.as_str()?.to_owned())).collect()
}

/// Covers GITBASE-101, "nothing is looked up for an operation of a person" (AGENTS.md rule 24): a person's operation has Git run the same commands, whether or
/// not the configuration names a program of the work tree, and none that only reads the configuration besides those of reading the repository.
#[test]
fn stage_all_when_a_person_wants_it_should_not_look_up_the_configuration() {
    // Arrange
    let mut configured = ConfiguredRepository::new();
    let trace = configured.repository.root().join("trace");
    let program = configured.repository.program().with_variable("GIT_TRACE2_EVENT", &trace);
    configured.shell = GitShell::with_program(&program).expect("the service can be created");
    configured.shell.open_solution(&configured.repository.folder());
    finish_all(&mut configured.shell);
    configured.shell.refresh();
    finish_all(&mut configured.shell);
    let _by_opening = traced_commands(&trace);
    configured.shell.refresh();
    finish_all(&mut configured.shell);
    let by_reading: BTreeSet<String> = traced_commands(&trace).into_iter().collect();

    // Act
    let without_program = configured.stage(None);
    let commands_without = traced_commands(&trace);
    configured.repository.git(["config", UNUSED_SETTING, PROGRAM]).expect("git works");
    let with_program = configured.stage(None);
    let commands_with = traced_commands(&trace);

    // Assert
    let added: BTreeSet<&String> = commands_with.iter().filter(|command| !by_reading.contains(*command)).collect();
    assert_eq!((without_program, with_program), (Answer::Worked, Answer::Worked));
    assert!(!by_reading.is_empty() && !added.is_empty(), "Git notes what it runs: {by_reading:?}, {added:?}");
    assert_eq!(commands_with, commands_without, "the program made a difference for a person");
    assert!(!added.iter().any(|command| command.contains("config") || command.contains("rev-parse")), "looked up for a person: {added:?}");
}
