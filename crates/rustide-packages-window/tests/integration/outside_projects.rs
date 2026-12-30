//! Behavior tests for what an agent does in the window of a solution that has a project outside of its folders (NUGET-100).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;

use crate::{
    packages_shell::failure_of,
    several_projects::{CHANGES, ProjectOnDisk, SeveralProjects, central_text},
    shop_host::ShopHost,
};

/// An agent that has said nothing about its folders.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A project in the folder of the solution.
const APP: ProjectOnDisk = ProjectOnDisk::new("Shop/App/App.csproj", "1.0.0");

/// A project outside of it.
const TOOLS: ProjectOnDisk = ProjectOnDisk::new("Elsewhere/Tools/Tools.csproj", "1.0.0");

/// Returns the shell in which only Tools has the package Hidden.Tea, for an agent with all permissions.
fn with_hidden_package() -> Result<SeveralProjects, String> {
    let several = SeveralProjects::new(ShopHost { further_packages: vec![("Tools", "Hidden.Tea", "7.7.7")], ..ShopHost::default() }, &[APP, TOOLS])?;
    several.shell.allow_agents(&CHANGES);
    several.select("installed", "Alpha");
    Ok(several)
}

/// Covers NUGET-100: an agent that names a package which only the project outside has, or that project, hears what it hears of one that does not exist.
#[test]
fn commands_when_only_a_project_outside_is_meant_should_answer_as_if_it_did_not_exist() {
    // Arrange
    let several = with_hidden_package().expect("the shell starts");
    let path = |relative: &str| several.files.path(relative).to_string_lossy().into_owned();
    let (outside, nowhere) = (path(TOOLS.path), path("Elsewhere/None/None.csproj"));
    let cases = [
        ("packages.select-package", "package", "Hidden.Tea", "Never.There"),
        ("packages.check-update", "package", "Hidden.Tea", "Never.There"),
        ("packages.check-project", "project", outside.as_str(), nowhere.as_str()),
    ];
    for (command, argument, hidden, unknown) in cases {
        // Act
        let [of_hidden, of_unknown] = [hidden, unknown].map(|name| failure_of(several.shell.run_for(AGENT, command, &[(argument, name)])));

        // Assert
        assert_eq!(of_hidden, of_unknown, "{command}");
    }
    assert_eq!(several.shell.state("/selected/name"), "Alpha");
    assert_eq!(several.shell.state("/checkedProjectCount"), 0);
}

/// Covers NUGET-100: a person selects the same package and checks the same project.
#[test]
fn commands_when_a_person_means_a_project_outside_should_do_it() {
    // Arrange
    let several = with_hidden_package().expect("the shell starts");

    // Act
    let checked = several.shell.run("packages.check-project", &[("project", &several.files.path(TOOLS.path).to_string_lossy())]);
    let checked_count = several.shell.state("/checkedProjectCount");
    let selected = several.shell.run("packages.select-package", &[("package", "Hidden.Tea")]);

    // Assert
    assert_eq!((checked, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((checked_count, several.shell.state("/selected/name")), (1.into(), "Hidden.Tea".into()));
}

/// Covers NUGET-100: an agent changes a central file inside of its folders although an unchecked project outside follows it too. That one is not named, neither
/// to the agent nor to the host, and its own file stays as it is. A person sees it in the preview.
#[test]
fn update_when_a_project_outside_follows_the_central_file_should_go_on_without_naming_it() {
    for (origin, is_named) in [(AGENT, false), (CommandOrigin::User, true)] {
        // Arrange
        let central = "Shop/Directory.Packages.props";
        let (app, tools) = (APP.following(central), TOOLS.following(central));
        let several = SeveralProjects::new(ShopHost::default(), &[app, tools]).expect("the shell starts");
        several.choose_for(&[app]);
        several.shell.allow_agents(&CHANGES);
        several.shell.run("packages.toggle-preview", &[]);
        several.let_restore_succeed();

        // Act
        let outcome = several.shell.run_for(origin, "packages.update", &[]);
        several.wait_for_question("packages.preview-changes");
        let previewed = several.question(origin).to_string();
        several.answer(origin, "apply");
        let (result, message) = several.wait_for_end();

        // Assert
        assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "succeeded"), "{origin:?}: {message}");
        assert_eq!((several.changed_files(), several.text(central)), (vec![central, central], central_text("1.2.0")), "{origin:?}");
        assert_eq!((previewed.contains("Tools"), message.contains("Tools")), (is_named, false), "{origin:?}: {previewed}");
        let told = several
            .shell
            .asked(|request| if let MessageToHost::PreparePackageChangeRequest(tried) = request { Some(tried.central_project_paths.clone()) } else { None });
        let named_paths = told.concat().iter().filter(|path| path.contains("Tools")).count();
        assert_eq!(named_paths > 0, is_named, "{origin:?}: {told:?}");
    }
}
