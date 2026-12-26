//! Integration tests for the limits of an agent that creates a project: its permission, its folders, whatever changes meanwhile, and the kinds that the user
//! has installed (specs/shell/new-project.md, NEWPROJ-055, NEWPROJ-056, NEWPROJ-061, NEWPROJ-097 and NEWPROJ-098).

use std::{fs, thread, time::Duration};

use rustide_commands::{AgentAccess, CommandId, CommandOrigin, PermissionNeed};
use rustide_host_protocol::CreateProjectOutcome;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DISCARD_UNSAVED_WORK, Evaluations, FolderPlace, OPEN_SOLUTIONS, fixtures::switch_agent_permissions_on,
};
use rustide_workspace::{EvaluationCause, EvaluationWork};
use serde_json::json;

use crate::{
    creation_shell::{ADD_NEW, CANCEL, CREATIONS, CreatingHost, CreationShell, LIST_KINDS, NEW, kinds, listed},
    new_project_shell::{AGENT, CONNECTION, OUTSIDE, SOLUTION, failure, succeeded},
};

/// What an agent is told when MCP was switched off before its creation could go on (MCPOPTIONS-043).
const MCP_IS_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// Returns whether an agent has written something that keeps Rustide from evaluating by itself (MCPOPTIONS-061).
fn is_written_by_an_agent(creation: &CreationShell) -> bool {
    creation.shell.context.update(|app| Evaluations::gate(app).decide(EvaluationCause::Rustide, EvaluationWork::Build).is_err())
}

/// Covers NEWPROJ-056, NEWPROJ-097 and NEWPROJ-098: both commands that create need Open Solutions; listing and cancelling need nothing.
#[test]
fn register_project_creation_when_agents_ask_what_they_need_should_name_open_solutions() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let needs_open_solutions = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]);

    // Act
    let access = [NEW, ADD_NEW, LIST_KINDS, CANCEL]
        .map(|id| creation.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).map(|command| command.agent_access));

    // Assert
    assert_eq!(access, [Some(needs_open_solutions), Some(needs_open_solutions), Some(AgentAccess::Harmless), Some(AgentAccess::Harmless)]);
}

/// Covers NEWPROJ-098: without Open Solutions an agent creates nothing, and no host is started.
#[test]
fn new_project_when_open_solutions_is_off_should_refuse_an_agent() {
    for is_new_solution in [true, false] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.switch_off(false);

        // Act
        let outcome = creation.begin_gate(true, is_new_solution);

        // Assert
        assert!(outcome.as_ref().is_err_and(|reason| reason.contains(OPEN_SOLUTIONS.name)), "case: a new solution: {is_new_solution}: {outcome:?}");
        assert!(creation.starts_no_host() && creation.is_untouched(), "case: a new solution: {is_new_solution}");
    }
}

/// Covers NEWPROJ-055 and NEWPROJ-089: the dialog is for people, so an agent that names no kind is told what is missing.
#[test]
fn new_project_when_an_agent_gives_no_parameter_should_name_the_kind() {
    for id in [NEW, ADD_NEW] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");

        // Act
        let outcome = creation.run(true, id, &[]);

        // Assert
        assert!(failure(&outcome).contains("kind"), "case: {id}: {outcome:?}");
    }
}

/// Covers NEWPROJ-042, NEWPROJ-056 and NEWPROJ-098: an agent creates in the folder of the solution and in one that it was given; the files count as written by
/// it.
#[test]
fn new_project_when_an_agent_may_use_the_folder_should_create_it() {
    for (location, is_given) in [("Shop/New", false), ("Outside", true)] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        if is_given {
            let folder = FolderPlace::new(creation.shell.files.path("Outside"));
            creation.shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![folder]));
        }
        let place = creation.path(location);

        // Act
        creation.begin(true, ADD_NEW, &[("kind", "console"), ("name", "Gate"), ("location", &place)]).expect("the creation starts");
        creation.creating_host().expect("the host is asked to create").create();
        let ended = creation.ended();

        // Assert
        assert_eq!(ended["result"], succeeded(), "case: {location}: {ended}");
        assert_eq!(creation.shell.projects().len(), 2, "case: {location}");
        assert!(is_written_by_an_agent(&creation), "case: {location}");
    }
}

/// Covers NEWPROJ-097: the kinds that the user has installed are the user's files. No request for an agent names their folder, so the host knows none of them.
#[test]
fn new_project_when_an_agent_creates_should_leave_the_kinds_of_the_user_out() {
    for is_an_agents in [true, false] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(is_an_agents, true).expect("the creation starts");

        // Act
        let asked = creation.tell_kinds().expect("the kinds are asked for");
        let request = creation.asked_to_create().expect("the host is asked to create").request;

        // Assert
        let expected = (!is_an_agents).then(|| creation.path("Settings"));
        assert_eq!((asked.user_settings_folder, request.user_settings_folder), (expected.clone(), expected), "case: an agent's: {is_an_agents}");
    }
}

/// Covers NEWPROJ-056, NEWPROJ-071 and NEWPROJ-098: a location outside, however it is spelled and whatever is there, is refused with one sentence. No host
/// starts, and nothing remembers it. So is a location inside from which the names lead out.
#[test]
fn new_project_when_an_agent_names_a_location_outside_should_always_say_the_same() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.files.write("Outside/Gate/notes.txt", "mine");
    creation.shell.files.write("Outside/File", "mine");
    let mut locations = vec![
        creation.path("Outside"),
        creation.path("Outside/File"),
        creation.path("Outside/Gone"),
        creation.path("Shop/../Outside"),
        creation.path("Shop/New/../../Outside"),
        creation.path("Shop2"),
        creation.path(""),
        "//rustide-test.invalid/share".to_owned(),
    ];
    if cfg!(windows) {
        locations.push(format!(r"\\?\{}", creation.path("Outside")));
        locations.push(creation.path("Outside").to_uppercase());
    }
    let before = creation.shell.state(CREATIONS);
    let everything = creation.shell.files.everything_below("");
    let mut problems = Vec::new();

    for location in &locations {
        for id in [NEW, ADD_NEW] {
            // Act
            let outcome = creation.run(true, id, &[("kind", "console"), ("name", "Gate"), ("location", location)]);

            // Assert
            let is_quiet = creation.starts_no_host() && creation.shell.state(CREATIONS) == before;
            if failure(&outcome) != OUTSIDE || !is_quiet {
                problems.push(format!("case: {id} {location}: {outcome:?}"));
            }
        }
    }
    assert_eq!(creation.shell.files.everything_below(""), everything);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-061, NEWPROJ-071 and NEWPROJ-098: a link in the solution's folder leads out. An agent creates nothing behind it and is not told what is
/// there; a person may.
#[test]
fn new_project_when_a_link_leads_outside_should_refuse_an_agent_and_not_a_person() {
    let mut problems = Vec::new();
    for (location, is_an_agents) in [("Linked", true), ("Linked/Gone", true), ("Linked/Full", true), ("Linked", false)] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.files.write("Outside/Full/Gate/notes.txt", "mine");
        creation.shell.files.link_folder("Shop/Linked", "Outside");
        let before = creation.shell.files.everything_below("Outside");

        // Act
        creation.begin(is_an_agents, ADD_NEW, &[("kind", "console"), ("name", "Gate"), ("location", location)]).expect("the creation starts");

        // Assert
        if is_an_agents {
            let ended = creation.ended();
            let is_right = (&ended["result"], &ended["message"]) == (&json!("failed"), &json!(OUTSIDE)) && creation.starts_no_host();
            if !is_right || creation.shell.files.everything_below("Outside") != before {
                problems.push(format!("case: {location}: {ended}"));
            }
        } else {
            assert!(creation.creating_host().is_ok(), "a person may: {}", creation.last_creation());
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-098: while the kinds are listed, or while the question is open, the location becomes a link that leads out. The host is never asked to
/// create.
#[test]
fn new_project_when_the_location_leads_out_before_the_request_should_not_ask_the_host() {
    for is_asked in [false, true] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        if is_asked {
            creation.shell.change_solution_file(Ok(SOLUTION));
        }
        creation.begin_gate(true, true).expect("the creation starts");
        let (mut host, request) = creation.listing_host().expect("the kinds are asked for");
        let told = listed(request.request_id, kinds());
        if is_asked {
            drop(host.send(&told));
            assert!(creation.wait_for_question().is_some(), "the person is asked");
        }

        // Act
        creation.shell.files.link_folder("Shop/New", "Outside");
        if is_asked {
            creation.answer(CommandOrigin::User, "save");
        } else {
            drop(host.send(&told));
        }
        let ended = creation.ended();

        // Assert
        assert_eq!((&ended["result"], &ended["message"]), (&json!("failed"), &json!(OUTSIDE)), "case: asked: {is_asked}: {ended}");
        let is_asked_to_create = creation.host.try_next_start().is_some_and(|mut started| started.try_receive().is_some());
        assert!(!is_asked_to_create, "case: asked: {is_asked}: the host was asked to create behind the link");
        assert_eq!(creation.below("Outside").len(), 2, "case: asked: {is_asked}: only the project that was there");
    }
}

/// Covers NEWPROJ-098: after the host has created everything, the folder of the new solution is replaced by a link that leads out, to a solution file of the
/// same name. An agent neither changes that file nor opens it.
#[test]
fn new_project_when_the_location_leads_out_before_the_solution_file_is_written_should_stop() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin_gate(true, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();
    creation.settle();
    fs::create_dir_all(creation.shell.files.path("Outside/Taken")).expect("the folder can be made");
    fs::rename(creation.shell.files.path("Shop/New/River"), creation.shell.files.path("Outside/Taken/River")).expect("the folder can be moved");
    creation.shell.files.link_folder("Shop/New/River", "Outside/Taken/River");
    let before = creation.shell.files.everything_below("Outside");

    // Act
    let outcome = host.created(Vec::new());
    host.respond(outcome);
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!((&ended["result"], &ended["message"]), (&json!("failed"), &json!(OUTSIDE)), "{ended}");
    assert_eq!(creation.shell.files.everything_below("Outside"), before, "nothing outside is changed or taken away");
    assert!(creation.is_untouched());
}

/// Where a creation is when the right to it is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The kinds are being listed.
    Listing,
    /// The question about unsaved work is open.
    Asking,
    /// The second host has not said yet that it is ready.
    Starting,
    /// The host was asked to create and has planned nothing.
    Requested,
    /// The host has written some of what it planned.
    Writing,
}

/// Covers NEWPROJ-098, MCPOPTIONS-041 and MCPOPTIONS-043: Open Solutions, or MCP itself, is switched off while an agent's creation goes on. It stops, has
/// failed with what is off, and nothing of it is left.
#[test]
fn new_project_when_the_agent_loses_the_right_should_stop_and_clean_up() {
    use Stage::{Asking, Listing, Requested, Starting, Writing};
    let mut problems = Vec::new();
    for (stage, is_mcp) in [Listing, Asking, Starting, Requested, Writing].into_iter().flat_map(|stage| [(stage, false), (stage, true)]) {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        if stage == Asking {
            creation.shell.change_solution_file(Ok(SOLUTION));
        }
        let before = creation.shell.files.everything_below("Shop");
        creation.begin_gate(true, true).expect("the creation starts");
        let mut silent = None;
        let mut creating: Option<CreatingHost> = None;
        match stage {
            Listing => silent = Some(creation.listing_host().expect("the kinds are asked for").0),
            Asking => {
                creation.tell_kinds().expect("the kinds are asked for");
                assert!(creation.wait_for_question().is_some(), "somebody is asked");
            }
            Starting => {
                creation.tell_kinds().expect("the kinds are asked for");
                silent = Some(creation.next_silent_host().expect("a second host is started"));
            }
            Requested | Writing => creating = Some(creation.creating_host().expect("the host is asked to create")),
        }
        if let Some(host) = creating.as_mut().filter(|_| stage == Writing) {
            host.plan_honestly();
            host.write();
            creation.settle();
        }

        // Act
        creation.shell.switch_off(is_mcp);
        if stage == Asking {
            creation.answer(CommandOrigin::User, "save");
        }
        creation.settle();
        let is_told = creating.as_mut().is_none_or(CreatingHost::is_cancelled);
        if let Some(mut host) = creating.take() {
            host.respond(CreateProjectOutcome::Cancelled);
        }
        drop(silent.take());
        let ended = creation.ended();

        // Assert
        let reason = if is_mcp { MCP_IS_OFF } else { OPEN_SOLUTIONS.name };
        let is_named = ended["message"].as_str().unwrap_or_default().contains(reason);
        let is_clean = creation.shell.files.everything_below("Shop") == before && creation.is_untouched();
        if ended["result"] != json!("failed") || !is_named || !is_clean || !is_told {
            problems.push(format!("{stage:?}, MCP: {is_mcp}: the host was told: {is_told}, clean: {is_clean}: {ended}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-069, NEWPROJ-098 and MCPOPTIONS-066: the right goes at each moment after the host has created everything. Before the solution file has the
/// project nothing is left; after it the project stays, and a solution that is not open by then is not opened.
#[test]
fn new_project_when_the_right_is_lost_after_the_host_is_done_should_leave_all_or_nothing() {
    let mut problems = Vec::new();
    for (is_mcp, is_new_solution, steps) in (0..10).flat_map(|steps| [(false, true, steps), (true, true, steps), (false, false, steps), (true, false, steps)]) {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(true, is_new_solution).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");
        let solution = host.solution_file().unwrap_or_else(|| creation.path("Shop/Shop.slnx"));
        let has_project = || fs::read_to_string(&solution).unwrap_or_default().contains("Gate.csproj");
        host.create();
        drop(host);
        thread::park_timeout(Duration::from_millis(20));
        creation.shell.take_steps(steps);
        let (is_written_before, open_before) = (has_project(), creation.open_solution());

        // Act
        creation.shell.switch_off(is_mcp);
        let ended = creation.ended();

        // Assert
        let is_there = creation.shell.files.path("Shop/New").exists();
        let is_right = if is_written_before {
            ended["result"] == succeeded() && is_there && has_project() && creation.open_solution() == open_before
        } else {
            ended["result"] == json!("failed") && !is_there && creation.is_untouched()
        };
        if !is_right {
            let case = format!("MCP: {is_mcp}, a new solution: {is_new_solution}, after {steps} steps");
            problems.push(format!("{case}: written before: {is_written_before}, files: {is_there}, open: {:?}: {ended}", creation.open_solution()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-072, NEWPROJ-098 and RECENTSLN-012: the question of a person's creation. An agent without Open Solutions cannot let it go on, nor give up
/// unsaved work without that permission. Once its answer counts, the files count as written by it.
#[test]
fn answer_question_when_an_agent_answers_for_a_persons_creation_should_need_what_follows() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let saved = creation.shell.change_solution_file(Ok(SOLUTION));
    creation.begin_gate(false, true).expect("the creation starts");
    creation.tell_kinds().expect("the kinds are asked for");
    assert!(creation.wait_for_question().is_some(), "the person is asked");
    let question = creation.shell.question();

    // Act
    let discarding = creation.answer(AGENT, "dont-save");
    creation.shell.switch_off(false);
    let saving = creation.answer(AGENT, "save");
    let after_the_refusals = (creation.shell.question(), *saved.borrow());
    creation.shell.context.update(|app| switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]));
    let allowed = creation.answer(AGENT, "save");
    creation.asked_to_create().expect("the host is asked to create").create();
    let ended = creation.ended();

    // Assert
    assert!(failure(&discarding).contains(DISCARD_UNSAVED_WORK.name), "{discarding:?}");
    assert!(failure(&saving).contains(OPEN_SOLUTIONS.name), "{saving:?}");
    assert_eq!(after_the_refusals, (question, 0), "the question stays, and nothing is saved");
    assert_eq!((failure(&allowed), &ended["result"]), ("", &succeeded()), "{ended}");
    assert!(is_written_by_an_agent(&creation));
}

/// Covers NEWPROJ-072 and NEWPROJ-098: a person has begun, and an agent answers whose folders do not have the location. The host is not asked to create for it.
#[test]
fn answer_question_when_the_location_is_outside_the_answering_agents_folders_should_create_nothing() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.change_solution_file(Ok(SOLUTION));
    let location = creation.path("Outside");
    creation.begin(false, NEW, &[("kind", "console"), ("name", "Gate"), ("location", &location)]).expect("the creation starts");
    creation.tell_kinds().expect("the kinds are asked for");
    assert!(creation.wait_for_question().is_some(), "the person is asked");

    // Act
    let outcome = creation.answer(AGENT, "save");

    // Assert
    let has_no_host = creation.starts_no_host();
    assert!(has_no_host, "{outcome:?}: {}", creation.last_creation());
    assert!(!creation.shell.files.path("Outside/Gate").exists() && creation.is_untouched());
    assert!(!format!("{outcome:?} {}", creation.shell.state_for_an_agent(CREATIONS)).contains("Gate"), "the agent is not told what it is about");
}

/// Covers NEWPROJ-096 and NEWPROJ-098: an agent may cancel a creation, also a person's and without a permission, because everything is as before then.
#[test]
fn cancel_when_an_agent_cancels_should_need_no_permission() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.switch_off(false);
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();

    // Act
    let outcome = creation.run(true, CANCEL, &[]);
    creation.settle();
    host.respond(CreateProjectOutcome::Cancelled);
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!((failure(&outcome), &ended["result"]), ("", &json!("cancelled")), "{ended}");
    assert!(!creation.shell.files.path("Shop/New").exists() && creation.is_untouched());
}
