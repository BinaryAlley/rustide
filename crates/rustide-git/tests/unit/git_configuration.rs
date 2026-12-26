//! Unit tests for [`GitConfiguration`] (GITBASE-101, GITBASE-103).

use std::{fs, path::Path};

use gpui::TestAppContext;
use rustide_commands::CommandOrigin;
use rustide_user_interface::FileAccess;

use crate::{
    GitConfiguration,
    agent_reach::AgentReach,
    fixtures::TestRepository,
    git_configuration::{ProgramUse, read_configuration},
};

/// Returns what an agent without folders of its own may change in the work tree `top_folder`.
fn reach(top_folder: &Path) -> AgentReach {
    let context = TestAppContext::single();
    let access = context.update(|app| FileAccess::of(app, CommandOrigin::Agent(None)));
    AgentReach::of(top_folder, &access).expect("the folder is there")
}

/// Returns the configuration that has `value` for `name`, as Git prints one that stands in the file `file`.
fn configuration(file: &str, name: &str, value: &str) -> GitConfiguration {
    GitConfiguration::parse(format!("file:{file}\0{name}\n{value}\0").as_bytes())
}

/// Covers GITBASE-101 for forms that need care: how Git reads a value differs from setting to setting.
#[test]
fn names_changeable_program_when_values_have_special_forms_should_read_them_as_git_does() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder is made");
    fs::write(folder.path().join("run"), "").expect("the file can be written");
    fs::write(folder.path().join("a=b"), "").expect("the file can be written");
    let reach = reach(folder.path());
    let cases = [
        ("core.fsmonitor", "true", false),
        ("core.fsmonitor", "run", true),
        ("pager.log", "off", false),
        ("gpg.program", "/opt/my tools/gpg", false),
        ("gpg.program", "my tools/gpg", true),
        ("core.askpass", "~/bin/ask", false),
        ("credential.helper", "", false),
        ("credential.helper", "store --file=/etc/x", false),
        ("credential.helper", "!run", true),
        ("submodule.a.update", "rebase", false),
        ("submodule.a.update", "!run", true),
        ("remote.a.pushurl", "ext::run", true),
        ("remote.a.url", "https://example.invalid/run", false),
        ("core.editor", "'/opt/my tools/editor' --wait", false),
        ("core.editor", "sh '/bin/sh run'", true),
        ("core.editor", "sh -c \"sh -c 'x tools/later'\"", true),
        ("core.editor", "x a=b", true),
        ("core.editor", "x a=c", false),
        ("core.editor", "x --server=https://example.invalid/x", false),
        ("core.editor", "$UNKNOWN", false),
        ("core.editor", "/opt/*/editor", true),
        ("filter.a.b.clean", "run", true),
        ("user.name", "run", false),
    ];
    for (name, value, expected) in cases {
        // Act
        let names_program = configuration(".git/config", name, value).names_changeable_program(&reach, ProgramUse::Any);

        // Assert
        assert_eq!(names_program, expected, "case: {name} = {value}");
    }
}

/// Covers a value that is not text, a setting without a value and what is no setting at all.
#[test]
fn parse_when_git_prints_something_odd_should_keep_what_may_name_a_program() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder is made");
    let reach = reach(folder.path());
    let cases: [(&str, &[u8], bool); 5] = [
        ("nothing", b"", false),
        ("no value", b"file:.git/config\0core.editor\0", false),
        ("no name", b"file:.git/config\0editor\nrun/x\0", false),
        ("no text", b"file:.git/config\0core.editor\n\xff\xfe\0", true),
        ("from the command line", b"command line:\0core.editor\nrun/x\0", true),
    ];
    for (case, output, expected) in cases {
        // Act
        let names_program = GitConfiguration::parse(output).names_changeable_program(&reach, ProgramUse::Any);

        // Assert
        assert_eq!(names_program, expected, "case: {case}");
    }
}

/// Covers GITBASE-101, "A configuration file that the agent may change", and GITBASE-103, "Which programs".
#[test]
fn names_changeable_program_when_the_agent_may_change_the_file_should_count_every_program_for_that_use() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder is made");
    let reach = reach(folder.path());
    let cases = [
        ("shared", "core.editor", [true, false]),
        ("shared", "filter.a.clean", [true, true]),
        ("shared", "gpg.x509.program", [true, true]),
        ("shared", "user.name", [false, false]),
        (".git/config", "filter.a.clean", [false, false]),
    ];
    for (file, name, expected) in cases {
        // Act
        let settings = configuration(file, name, "example");
        let answers = [ProgramUse::Any, ProgramUse::Reading].map(|program_use| settings.names_changeable_program(&reach, program_use));

        // Assert
        assert_eq!(answers, expected, "case: {name} in {file}");
    }
}

/// Covers GITBASE-103, "when the configuration takes in a file that the agent may change", whether that is there or not and whether its condition holds.
#[test]
fn takes_in_changeable_file_when_files_are_included_should_count_those_of_the_work_tree() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder is made");
    let reach = reach(folder.path());
    let cases = [
        (".git/config", "include.path", "../later", true),
        (".git/config", "include.path", "own", false),
        (".git/config", "include.path", "~/shared", false),
        (".git/config", "includeIf.onbranch:main.path", "../later", true),
        (".git/config", "core.editor", "../later", false),
        ("shared", "user.name", "Ada", true),
    ];
    for (file, name, value, expected) in cases {
        // Act
        let takes_in = configuration(file, name, value).takes_in_changeable_file(&reach);

        // Assert
        assert_eq!(takes_in, expected, "case: {name} = {value} in {file}");
    }
}

/// Covers reading with the installed Git: the files are named from the top folder, and where there is no repository there is an answer or a reason.
#[test]
fn read_configuration_when_there_is_a_repository_should_return_its_settings_with_their_files() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let reach = reach(&repository.folder());
    let read = || read_configuration(&repository.program(), &repository.folder()).expect("git answers");

    // Act
    let before = read();
    repository.write("shared", "[filter \"words\"]\n\tclean = cat\n").expect("the folder is writable");
    repository.git(["config", "include.path", "../shared"]).expect("git works");
    let after = read();

    // Assert
    let answers = [before, after].map(|settings| (settings.takes_in_changeable_file(&reach), settings.names_changeable_program(&reach, ProgramUse::Reading)));
    assert_eq!(answers, [(false, false), (true, true)]);
}

/// Covers GITBASE-101: whoever asks learns why Git did not answer.
#[test]
fn read_configuration_when_the_configuration_is_broken_should_return_what_git_said() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write(".git/config", "[broken").expect("the folder is writable");

    // Act
    let result = read_configuration(&repository.program(), &repository.folder());

    // Assert
    assert!(result.is_err_and(|problem| !problem.is_empty()));
}
