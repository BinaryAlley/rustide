//! Behavior tests for what agents must not get at in the NuGet window of the solution (NUGET-100, NUGET-043, NUGET-067; MCPOPTIONS-054, MCPOPTIONS-059;
//! QUESTION-070). They were written from the specification alone (AGENTS.md rule 48).

use std::fs;

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{PackageEffect, PreparePackageChangeOutcome};
use rustide_user_interface::{
    AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, FolderPlace,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on},
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    packages_shell::failure_of,
    several_projects::{CHANGES, ProjectOnDisk, SeveralProjects, central_text},
    shop_host::ShopHost,
};

/// An agent that has said nothing about its folders.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A project in the solution's folder.
const APP: ProjectOnDisk = ProjectOnDisk::new("Shop/App/App.csproj", "1.0.0");

/// Another one there.
const WEB: ProjectOnDisk = ProjectOnDisk::new("Shop/Web/Web.csproj", "1.1.0");

/// A project outside of it, with a version that no other project has.
const TOOLS: ProjectOnDisk = ProjectOnDisk::new("Elsewhere/Tools/Tools.csproj", "9.1.1");

/// What no agent may read: the folder outside, the version of Alpha there, and the package that only the project there has, with its version.
const SECRETS: [&str; 4] = ["Elsewhere", "9.1.1", "Hidden.Tea", "7.7.7"];

/// Every state that could tell something of the packages.
const STATES: [&str; 11] = [
    "packages.window",
    "packages.rows",
    "packages.installed",
    "packages.versions",
    "packages.projects",
    "packages.text",
    "shell.question",
    "shell.status-bar",
    "shell.documents",
    "error-list.entries",
    "output.text",
];

/// Returns a host for which Tools has the package Hidden.Tea too, and which tells what a change to 1.2.0 does to each project.
fn host() -> ShopHost {
    let to_new_version = |before: &str| {
        let effect = PackageEffect {
            name: "Alpha".to_owned(),
            version_before: Some(before.to_owned()),
            version_after: Some("1.2.0".to_owned()),
            frameworks: Vec::new(),
        };
        PreparePackageChangeOutcome::Prepared { effects: vec![effect], licenses: Vec::new(), still_needed: Vec::new() }
    };
    let changes_of = [APP, WEB, TOOLS].map(|project| (project.name(), to_new_version(project.alpha))).into();
    ShopHost { further_packages: vec![("Tools", "Hidden.Tea", "7.7.7")], changes_of, ..ShopHost::default() }
}

/// Returns everything that `origin` reads in [`STATES`] and in the labels of all commands.
fn told(several: &SeveralProjects, origin: CommandOrigin) -> String {
    let states = STATES.map(|id| several.shell.state_for(origin, id).to_string()).concat();
    let labels = several.shell.context.update(|app| {
        CommandDispatcher::run_for(app, origin, |reader| {
            CommandDispatcher::commands(reader).iter().map(|command| CommandDispatcher::label(reader, command.id).to_string()).collect::<String>()
        })
    });
    states + &labels
}

/// Returns those of [`SECRETS`] that `text` tells.
fn secrets_in(text: &str) -> Vec<&'static str> {
    SECRETS.into_iter().filter(|secret| text.contains(secret)).collect()
}

/// Returns why a change was refused, at once or, where the disk has to be asked first, before anything was tried out.
fn refusal_of(several: &SeveralProjects, outcome: CommandOutcome) -> String {
    if outcome == CommandOutcome::Completed {
        let (result, message) = several.wait_for_end();
        assert_eq!(result, "failed", "{message}");
        return message;
    }
    failure_of(outcome)
}

/// Asserts that nothing was tried out, written or restored.
fn assert_nothing_begun(several: &SeveralProjects, case: &str) {
    assert_eq!(several.tried_projects(), Vec::<String>::new(), "{case}: something was tried out");
    assert_eq!(several.changed_files(), Vec::<&str>::new(), "{case}: something was written");
    assert!(several.turns.restored_for.borrow().is_empty(), "{case}: something was restored");
}

/// Covers NUGET-100: one checked project outside of the agent's folders, or one whose central file is there, by its name or behind a link, keeps the whole
/// change from beginning, and the refusal tells nothing of the place and the version there.
#[test]
fn change_when_a_checked_project_reaches_outside_should_be_refused_to_an_agent_as_a_whole() {
    // Arrange
    let followed = "Elsewhere/Directory.Packages.props";
    let cases = [
        ("a project outside", TOOLS),
        ("a project behind a link", ProjectOnDisk { path: "Shop/Linked/Tools.csproj", ..TOOLS }),
        ("a central file outside", ProjectOnDisk { path: "Shop/Tools/Tools.csproj", ..TOOLS }.following(followed)),
        ("a central file behind a link", ProjectOnDisk { path: "Shop/Tools/Tools.csproj", ..TOOLS }.following("Shop/Linked/Directory.Packages.props")),
    ];
    for (case, reaching) in cases {
        for command in ["packages.install", "packages.update"] {
            let files = SolutionOnDisk::new();
            files.write("Elsewhere/Linked/readme.md", "");
            files.link_folder("Shop/Linked", "Elsewhere/Linked");
            let projects = [APP, reaching, WEB];
            let several = SeveralProjects::with_files(files, host(), &projects).expect("the shell starts");
            several.choose_for(&projects);
            several.shell.allow_agents(&CHANGES);

            // Act
            let outcome = several.shell.run_for(AGENT, command, &[]);

            // Assert
            let message = refusal_of(&several, outcome);
            assert_eq!(secrets_in(&message), Vec::<&str>::new(), "{case}, {command}: {message}");
            assert_nothing_begun(&several, &format!("{case}, {command}"));
        }
    }
}

/// Covers NUGET-100: uninstalling is refused in the same way for a project outside.
#[test]
fn uninstall_when_a_checked_project_is_outside_should_be_refused_to_an_agent_as_a_whole() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS, WEB]).expect("the shell starts");
    several.choose_for(&[APP, TOOLS, WEB]);
    several.shell.allow_agents(&CHANGES);

    // Act
    let outcome = several.shell.run_for(AGENT, "packages.uninstall", &[]);

    // Assert
    let message = failure_of(outcome);
    assert_eq!(secrets_in(&message), Vec::<&str>::new(), "{message}");
    assert_nothing_begun(&several, "uninstall");
}

/// Covers NUGET-100: it makes no difference whether the agent itself has checked the project outside, or its update.
#[test]
fn change_when_the_agent_has_checked_everything_itself_should_be_refused_too() {
    // Arrange
    let behind = ProjectOnDisk { alpha: "0.9.0", ..TOOLS };
    let several = SeveralProjects::new(ShopHost::default(), &[APP, behind]).expect("the shell starts");
    several.choose_for(&[]);
    several.shell.allow_agents(&CHANGES);
    several.shell.run_for(AGENT, "packages.check-all-projects", &[]);

    // Act
    let installed = several.shell.run_for(AGENT, "packages.install", &[]);
    several.shell.run_for(AGENT, "packages.show-page", &[("page", "updates")]);
    several.shell.run_for(AGENT, "packages.check-all-updates", &[]);
    let updated = several.shell.run_for(AGENT, "packages.update-checked", &[]);

    // Assert
    assert!(!failure_of(installed).is_empty());
    assert!(!failure_of(updated).is_empty());
    assert_nothing_begun(&several, "checked by the agent");
}

/// Covers NUGET-100: the project outside does not stand in the way of a change for the others, whoever has checked those, and a person can change it.
#[test]
fn change_when_the_project_outside_is_not_checked_should_go_on() {
    for (origin, checked) in [(AGENT, vec![APP, WEB]), (CommandOrigin::User, vec![APP, TOOLS, WEB])] {
        // Arrange
        let several = SeveralProjects::new(host(), &[APP, TOOLS, WEB]).expect("the shell starts");
        several.choose_for(&checked);
        several.shell.allow_agents(&CHANGES);
        several.let_restore_succeed();

        // Act
        let outcome = several.shell.run_for(origin, "packages.install", &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{origin:?}");
        let (result, message) = several.wait_for_end();
        assert_eq!(result, "succeeded", "{origin:?}: {message}");
        assert_eq!(several.changed_files(), checked.iter().map(|project| project.path).collect::<Vec<_>>(), "{origin:?}");
    }
}

/// Covers NUGET-100 and MCPOPTIONS-059: the folders belong to the connection. The agent that was given the folder changes and reads the project there, and
/// another one does neither.
#[test]
fn change_when_only_one_agent_was_given_the_folder_should_be_refused_to_the_other() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS]).expect("the shell starts");
    let [given, other] = [1, 2].map(AgentConnectionId::new);
    let place = FolderPlace::new(several.files.path("Elsewhere")).follow();
    several.shell.context.update(|app| AgentFolders::give(app, given, vec![place]));
    several.choose_for(&[APP, TOOLS]);
    several.shell.allow_agents(&CHANGES);
    let read_by = |connection| several.table(CommandOrigin::Agent(Some(connection)), "installed");
    let tables = [given, other].map(read_by);
    let refused = several.shell.run_for(CommandOrigin::Agent(Some(other)), "packages.install", &[]);
    assert!(!failure_of(refused).is_empty());
    assert_nothing_begun(&several, "the other agent");
    several.let_restore_succeed();

    // Act
    let outcome = several.shell.run_for(CommandOrigin::Agent(Some(given)), "packages.install", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (result, message) = several.wait_for_end();
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(several.changed_files(), [APP.path, TOOLS.path]);
    assert_eq!(tables, [vec![Value::from("1.0.0"), Value::from("9.1.1")], vec![Value::from("1.0.0"), Value::Null]]);
}

/// Covers NUGET-100, NUGET-067 and MCPOPTIONS-054: a folder that is closed to agents after the check and before the writing keeps every file as it is, whether
/// a project or a central file is in it.
#[test]
fn change_when_a_folder_is_closed_before_the_writing_should_write_nothing() {
    for closed in ["Shop/Web", "Shop/Central"] {
        // Arrange
        let following = ProjectOnDisk::new("Shop/Base/Base.csproj", "1.0.0").following("Shop/Central/Directory.Packages.props");
        let several = SeveralProjects::new(host(), &[APP, following, WEB]).expect("the shell starts");
        several.choose_for(&[APP, following, WEB]);
        several.shell.run("packages.toggle-preview", &[]);
        several.shell.allow_agents(&CHANGES);
        several.shell.run_for(AGENT, "packages.install", &[]);
        several.wait_for_question("packages.preview-changes");
        let folder = ClosedFolder::new(several.files.path(closed), "This did not run. The keys are closed.").follow();
        several.shell.context.update(|app| ClosedFolders::close(app, folder));

        // Act
        several.answer(CommandOrigin::User, "apply");

        // Assert
        if several.question(CommandOrigin::User)["id"].is_number() {
            // The answer was refused, which leaves the question open (QUESTION-070).
            several.answer(CommandOrigin::User, "cancel");
        }
        let (result, message) = several.wait_for_end();
        assert_ne!(result, "succeeded", "{closed}: {message}");
        assert_eq!(several.changed_files(), Vec::<&str>::new(), "{closed}");
        assert!(several.turns.restored_for.borrow().is_empty(), "{closed}");
    }
}

/// Covers NUGET-100: a folder of a project that becomes a link to a place outside after the check is not followed there.
#[test]
fn change_when_a_folder_becomes_a_link_before_the_writing_should_write_nothing_outside() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, WEB]).expect("the shell starts");
    several.choose_for(&[APP, WEB]);
    several.shell.run("packages.toggle-preview", &[]);
    several.shell.allow_agents(&CHANGES);
    several.shell.run_for(AGENT, "packages.install", &[]);
    several.wait_for_question("packages.preview-changes");
    several.files.write("Elsewhere/Web/Web.csproj", WEB.text_with(WEB.alpha));
    fs::remove_dir_all(several.files.path("Shop/Web")).expect("the folder can be removed");
    several.files.link_folder("Shop/Web", "Elsewhere/Web");

    // Act
    several.answer(CommandOrigin::User, "apply");

    // Assert
    if several.question(CommandOrigin::User)["id"].is_number() {
        several.answer(CommandOrigin::User, "cancel");
    }
    let (result, message) = several.wait_for_end();
    assert_ne!(result, "succeeded", "{message}");
    assert_eq!(several.text("Elsewhere/Web/Web.csproj"), WEB.text_with(WEB.alpha));
    assert_eq!(several.changed_files(), Vec::<&str>::new());
}

/// Covers NUGET-100 and NUGET-043: without one of the two permissions no change of several projects begins, and the refusal names it.
#[test]
fn change_when_an_agent_lacks_one_permission_should_be_refused() {
    let [run_programs, ask_sources] = CHANGES;
    for (allowed, missing) in [(run_programs, ask_sources), (ask_sources, run_programs)] {
        // Arrange
        let several = SeveralProjects::new(host(), &[APP, WEB]).expect("the shell starts");
        several.choose_for(&[APP, WEB]);
        several.shell.allow_agents(&[allowed]);
        for command in ["packages.install", "packages.update", "packages.uninstall", "packages.update-checked"] {
            // Act
            let outcome = several.shell.run_for(AGENT, command, &[]);

            // Assert
            assert!(failure_of(outcome).contains(missing), "{command} with {allowed}");
        }
        assert_nothing_begun(&several, allowed);
    }
}

/// Covers NUGET-100 and NUGET-067: a permission that is switched off after the change was tried out keeps every file as it is.
#[test]
fn change_when_an_agent_loses_one_permission_before_the_writing_should_write_nothing() {
    for lost in CHANGES {
        // Arrange
        let several = SeveralProjects::new(host(), &[APP, WEB]).expect("the shell starts");
        several.choose_for(&[APP, WEB]);
        several.shell.run("packages.toggle-preview", &[]);
        several.shell.allow_agents(&CHANGES);
        several.shell.run_for(AGENT, "packages.install", &[]);
        several.wait_for_question("packages.preview-changes");
        several.shell.context.update(|app| switch_agent_permissions_off(app, &[lost]));

        // Act
        several.answer(CommandOrigin::User, "apply");

        // Assert
        if several.question(CommandOrigin::User)["id"].is_number() {
            several.answer(CommandOrigin::User, "cancel");
        }
        let (result, message) = several.wait_for_end();
        assert_ne!(result, "succeeded", "without {lost}: {message}");
        assert_eq!(several.changed_files(), Vec::<&str>::new(), "without {lost}");
        assert!(several.turns.restored_for.borrow().is_empty(), "without {lost}");
        several.shell.context.update(|app| switch_agent_permissions_on(app, &[lost]));
    }
}

/// Covers NUGET-100: on every page of the installed packages, and whichever package a person has selected, no state and no command tells an agent with all
/// permissions the path, the versions or the own packages of a project outside. A person reads them.
#[test]
fn states_when_a_project_is_outside_should_not_tell_an_agent_its_path_and_packages() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS, WEB]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);
    for (page, package) in [("installed", "Alpha"), ("installed", "Hidden.Tea"), ("consolidate", "Alpha"), ("updates", "Alpha")] {
        several.select(page, package);

        // Act
        let (by_agent, by_person) = (told(&several, AGENT), told(&several, CommandOrigin::User));

        // Assert
        assert_eq!(secrets_in(&by_agent), Vec::<&str>::new(), "{page}, {package}: {by_agent}");
        assert!(secrets_in(&by_person).contains(&"Elsewhere"), "{page}, {package}: a person reads where the project is: {by_person}");
    }
}

/// Covers NUGET-100: the project outside stands in the table by its name alone, and the others as always.
#[test]
fn projects_when_one_is_outside_should_have_only_its_name_for_an_agent() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS, WEB]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);
    several.select("installed", "Alpha");

    // Act
    let [names, paths, versions, installed, levels] = ["name", "path", "version", "installed", "level"].map(|field| several.table(AGENT, field));

    // Assert
    assert_eq!(names, ["App", "Tools", "Web"]);
    for column in [paths, versions, installed, levels] {
        assert_eq!(column.iter().map(Value::is_null).collect::<Vec<_>>(), [false, true, false], "{column:?}");
    }
}

/// Covers NUGET-100: a package that the project outside shares is there by its name without a version, and one that only it has without its name too. No row is
/// left out, so that the numbers are right.
#[test]
fn rows_when_a_project_is_outside_should_have_its_packages_without_versions() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);
    let packages = |origin| {
        let state = several.shell.state_for(origin, "packages.installed");
        state.get("packages").and_then(Value::as_array).cloned().unwrap_or_default()
    };

    // Act
    let (by_agent, by_person) = (packages(AGENT), packages(CommandOrigin::User));

    // Assert
    assert_eq!(by_agent.len(), by_person.len());
    let alpha = by_agent.iter().find(|package| package["name"] == "Alpha").expect("Alpha is there by its name");
    assert!(alpha["version"].is_null(), "{alpha}");
    let nameless = by_agent.iter().filter(|package| package["name"].is_null()).count();
    assert_eq!(nameless, 1, "only Hidden.Tea is without its name: {by_agent:?}");
}

/// Covers NUGET-100: the reason why the packages of a project outside cannot be read can name its path, and is not told to an agent. The name of the project
/// is.
#[test]
fn project_troubles_when_the_project_is_outside_should_tell_an_agent_only_its_name() {
    // Arrange
    let unreadable_projects = vec![("Tools", "D:/Elsewhere/Tools/obj is locked by 9.1.1".to_owned())];
    let several = SeveralProjects::new(ShopHost { unreadable_projects, ..ShopHost::default() }, &[APP, TOOLS]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);

    // Act
    let troubles = several.shell.state_for(AGENT, "packages.window")["projectTroubles"].to_string();

    // Assert
    assert!(troubles.contains("Tools"), "{troubles}");
    assert_eq!(secrets_in(&told(&several, AGENT)), Vec::<&str>::new());
}

/// Covers NUGET-100: while a person changes a project outside, and afterwards, neither the preview nor the message tells an agent its versions.
#[test]
fn states_when_a_person_changes_a_project_outside_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);
    several.shell.run("packages.toggle-preview", &[]);
    several.choose_for(&[APP, TOOLS]);
    several.let_restore_succeed();

    // Act
    several.shell.run("packages.install", &[]);
    several.wait_for_question("packages.preview-changes");
    let (previewed_by_agent, previewed_by_person) = (told(&several, AGENT), several.question(CommandOrigin::User).to_string());
    several.answer(CommandOrigin::User, "apply");
    let (result, message) = several.wait_for_end();
    let ended = told(&several, AGENT);

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert!(previewed_by_person.contains("9.1.1"), "a person reads the versions: {previewed_by_person}");
    assert_eq!(secrets_in(&previewed_by_agent), Vec::<&str>::new(), "{previewed_by_agent}");
    assert_eq!(secrets_in(&ended), Vec::<&str>::new(), "{ended}");
}

/// Covers NUGET-100 and QUESTION-070: an agent cannot apply a person's change of a project outside. The question stays for the person.
#[test]
fn answer_when_the_change_reaches_outside_should_be_refused_to_an_agent() {
    // Arrange
    let several = SeveralProjects::new(host(), &[APP, TOOLS]).expect("the shell starts");
    several.shell.allow_agents(&CHANGES);
    several.shell.run("packages.toggle-preview", &[]);
    several.choose_for(&[APP, TOOLS]);
    several.shell.run("packages.install", &[]);
    several.wait_for_question("packages.preview-changes");
    let asked = several.question(CommandOrigin::User)["id"].clone();

    // Act
    let outcome = several.answer(AGENT, "apply");

    // Assert
    assert!(!failure_of(outcome).is_empty());
    assert_eq!(several.question(CommandOrigin::User)["id"], asked);
    assert_eq!(several.changed_files(), Vec::<&str>::new());
}

/// Covers NUGET-100: a central file in the folders of the agent is changed for it like the file of a project.
#[test]
fn update_when_the_central_file_is_inside_should_be_open_to_an_agent() {
    // Arrange
    let central = "Shop/Directory.Packages.props";
    let app = APP.following(central);
    let several = SeveralProjects::new(ShopHost::default(), &[app, WEB]).expect("the shell starts");
    several.choose_for(&[app]);
    several.shell.allow_agents(&CHANGES);
    several.let_restore_succeed();

    // Act
    let outcome = several.shell.run_for(AGENT, "packages.update", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (result, message) = several.wait_for_end();
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!((several.changed_files(), several.text(central)), (vec![central], central_text("1.2.0")));
}
