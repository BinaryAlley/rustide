//! Integration tests for [`SolutionLoad`].

use std::{fs, path::PathBuf};

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_workspace::{
    AgentChange, EvaluationCause, EvaluationGate, EvaluationRefusal, EvaluationWork, HostLaunchOptions, SolutionLoad, SolutionLoadEvent, WorkspaceError,
    fixtures::{FakeHostProgram, persons_clearance},
};

/// Returns every event of `load`, in order, until its last one.
fn collect_events(load: &SolutionLoad) -> Vec<SolutionLoadEvent> {
    let mut events = Vec::new();
    while let Ok(event) = load.events().recv_blocking() {
        let is_last = matches!(event, SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_));
        events.push(event);
        if is_last {
            break;
        }
    }
    events
}

#[test]
fn start_when_solution_has_no_projects_should_read_it_and_finish_without_a_host() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(path, options, persons_clearance());

    // Assert
    let events = collect_events(&load);
    assert!(matches!(events.as_slice(), [SolutionLoadEvent::SolutionRead(_), SolutionLoadEvent::Finished]), "events: {events:?}");
}

/// Covers SECTX-055 and SECTX-059: a project that was unloaded is named before the solution, and nothing is evaluated for it. The options start no host.
#[test]
fn start_without_when_every_project_is_unloaded_should_name_those_of_the_solution_and_evaluate_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "<Solution><Project Path=\"Core/Core.csproj\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let core = folder.path().join("Core").join("Core.csproj");
    let (sender, unloaded) = async_channel::bounded(1);
    sender.try_send(vec![core.clone(), folder.path().join("Gone.csproj")]).expect("the channel has room");

    // Act
    let load = SolutionLoad::start_without(unloaded, path, options, persons_clearance());

    // Assert
    let events = collect_events(&load);
    let [SolutionLoadEvent::ProjectsUnloaded(projects), SolutionLoadEvent::SolutionRead(_), SolutionLoadEvent::Finished] = events.as_slice() else {
        panic!("events: {events:?}");
    };
    assert_eq!(projects, &[core]);
}

#[test]
fn start_when_solution_file_is_missing_should_fail_at_once() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(folder.path().join("Missing.slnx"), options, persons_clearance());

    // Assert
    let events = collect_events(&load);
    assert!(matches!(events.as_slice(), [SolutionLoadEvent::Failed(WorkspaceError::SolutionFileUnreadable { .. })]), "events: {events:?}");
}

/// Covers RECENTSLN-010: whether a solution can be opened is known without opening it, with the reason that opening it gives.
#[test]
fn check_when_the_solution_file_is_there_missing_or_damaged_should_say_whether_it_can_be_opened() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let [good, missing, damaged] = ["Good.slnx", "Missing.slnx", "Damaged.slnx"].map(|name| folder.path().join(name));
    fs::write(&good, "<Solution><Project Path=\"Gone/Gone.csproj\" /></Solution>").expect("the solution file can be written");
    fs::write(&damaged, "<Solution").expect("the solution file can be written");

    // Act
    let checked = [&good, &missing, &damaged].map(|path| SolutionLoad::check(path));

    // Assert
    assert!(checked[0].is_ok(), "a project that is gone does not keep the solution from opening: {:?}", checked[0]);
    assert!(matches!(checked[1], Err(WorkspaceError::SolutionFileUnreadable { .. })), "{:?}", checked[1]);
    assert!(checked[2].is_err());
}

/// The solution file of the older format that names the pairs `Release|x64` and `Staging|x64`, in this order.
const OLDER_FORMAT: &str = "Microsoft Visual Studio Solution File, Format Version 12.00
Project(\"{9A19103F-16F7-4668-BE54-9A1E7A4F7556}\") = \"App\", \"App\\App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"
EndProject
Global
\tGlobalSection(SolutionConfigurationPlatforms) = preSolution
\t\tRelease|x64 = Release|x64
\t\tStaging|x64 = Staging|x64
\tEndGlobalSection
\tGlobalSection(ProjectConfigurationPlatforms) = postSolution
\t\t{11111111-1111-1111-1111-111111111111}.Release|x64.ActiveCfg = Debug|Any CPU
\tEndGlobalSection
EndGlobal
";

/// Covers BUILDCONFIG-025 and BUILDCONFIG-020: the first reading of a solution names the solution file, and the default pair as the solution names it, not
/// the pair that the file gives the project: finding that one is the host's work.
#[test]
fn start_when_the_solution_is_read_first_should_ask_for_its_projects_in_its_default_pair() {
    let named = "<Configurations><BuildType Name=\"Staging\" /><BuildType Name=\"Release\" /><Platform Name=\"x64\" /></Configurations>";
    let mapped = "<Project Path=\"App/App.csproj\"><BuildType Project=\"Debug\" /><Platform Project=\"AnyCPU\" /></Project>";
    let cases = [
        ("Silent.slnx", "<Solution><Project Path=\"App/App.csproj\" /></Solution>".to_owned(), ("Debug", "Any CPU")),
        ("Named.slnx", format!("<Solution>{named}{mapped}</Solution>"), ("Staging", "x64")),
        ("Older.sln", OLDER_FORMAT.to_owned(), ("Release", "x64")),
    ];
    for (name, text, (configuration, platform)) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let (path, project) = (folder.path().join(name), folder.path().join("App").join("App.csproj"));
        fs::write(&path, text).expect("the solution file can be written");
        let program = FakeHostProgram::reporting(&[(&project, Vec::new())]).expect("the program can be written");

        // Act
        let load = SolutionLoad::start(path.clone(), program.launch_options(), persons_clearance());

        // Assert
        let events = collect_events(&load);
        assert_eq!(events.last(), Some(&SolutionLoadEvent::Finished), "case: {name}");
        let request = program.received_request().expect("the host was asked");
        assert_eq!(request.solution_path, path.to_string_lossy(), "case: {name}");
        assert_eq!((request.configuration.as_deref(), request.platform.as_deref()), (Some(configuration), Some(platform)), "case: {name}");
    }
}

#[test]
fn start_when_host_cannot_start_should_read_the_solution_then_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(path, options, persons_clearance());

    // Assert
    let events = collect_events(&load);
    assert!(
        matches!(events.as_slice(), [SolutionLoadEvent::SolutionRead(_), SolutionLoadEvent::Failed(WorkspaceError::HostStartFailed { .. })]),
        "events: {events:?}"
    );
}

#[test]
fn with_events_when_events_are_sent_should_hand_them_on_in_order_without_a_host() {
    // Arrange
    let (sender, receiver) = async_channel::unbounded();
    let stopped = SolutionLoadEvent::Failed(WorkspaceError::HostStartFailed { reason: "the host is gone".to_owned() });
    let project_path = PathBuf::from("A.csproj");
    let evaluated =
        SolutionLoadEvent::ProjectEvaluated { project_path, outcome: ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() } };
    for event in [&evaluated, &stopped] {
        sender.try_send(event.clone()).expect("the receiver is open");
    }

    // Act
    let load = SolutionLoad::with_events(receiver);

    // Assert
    assert_eq!(collect_events(&load), [evaluated, stopped]);
}

/// Covers MCPOPTIONS-065 and MCPOPTIONS-066: the clearance is asked once more after the solution file was read and the host started.
#[test]
fn start_when_the_clearance_holds_no_longer_should_fail_without_evaluating() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "<Solution><Project Path=\"App.csproj\" /></Solution>").expect("the solution can be written");
    let program = FakeHostProgram::reporting(&[(&folder.path().join("App.csproj"), Vec::new())]).expect("the program can be written");
    let gate = EvaluationGate::default();
    let clearance = gate.decide(EvaluationCause::Rustide, EvaluationWork::Load).expect("no agent has written anything yet");
    drop(gate.begin_writing(AgentChange::of_files([folder.path().join("App.csproj")])));

    // Act
    let load = SolutionLoad::start(path, program.launch_options(), clearance);

    // Assert
    let events = collect_events(&load);
    assert_eq!(events.last(), Some(&SolutionLoadEvent::Failed(WorkspaceError::NotCleared(EvaluationRefusal::Waits))), "{events:?}");
    assert!(!events.iter().any(|event| matches!(event, SolutionLoadEvent::ProjectEvaluated { .. })), "{events:?}");
}
