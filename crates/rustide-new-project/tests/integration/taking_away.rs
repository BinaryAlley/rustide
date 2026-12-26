//! Integration tests for what is taken away after a creation that broke off, with hosts that lie, fail and end early, and with files that belong to somebody
//! else (specs/shell/new-project.md, NEWPROJ-045, NEWPROJ-086, NEWPROJ-087, NEWPROJ-095 and NEWPROJ-096).

use std::{fs, io, path::Path};

use rustide_host_protocol::{
    CreateProjectOutcome, CreateProjectResponse, CreationRefusal, MessageFromHost, ProjectCreationPlannedNotification, RequestId, encode_message_line,
};
use serde_json::{Value, json};

use crate::{
    creation_shell::{CANCEL, CreatingHost, CreationShell, KINDS, LIST_KINDS, write_file},
    new_project_shell::{SOLUTION, failure, succeeded},
};

/// What a host does after it has written what it planned.
type Ending = fn(&mut CreatingHost);

/// Returns every way in which a creation breaks off after files were written, with a name.
fn endings() -> Vec<(&'static str, Ending)> {
    vec![
        ("it says nothing more", |_| {}),
        ("it failed", |host| host.respond(CreateProjectOutcome::Failed { message: "the disk is full".to_owned() })),
        ("it says that it was cancelled, which nobody asked for", |host| host.respond(CreateProjectOutcome::Cancelled)),
        ("it refuses after its plan", |host| host.respond(CreateProjectOutcome::Refused { reason: CreationRefusal::NoProject })),
        ("a second plan", |host| {
            let second = vec![host.in_project("Other.cs")];
            host.plan(second, Vec::new());
            let outcome = host.created(Vec::new());
            host.respond(outcome);
        }),
        ("a line that is no message", |host| {
            drop(host.process.send_bytes(b"Hello from a kind of project\n"));
            let outcome = host.created(Vec::new());
            host.respond(outcome);
        }),
        ("half a line", |host| {
            let response = CreateProjectResponse { request_id: host.request.request_id, outcome: host.created(Vec::new()) };
            let line = encode_message_line(&MessageFromHost::CreateProjectResponse(response)).unwrap_or_default();
            drop(host.process.send_bytes(line.as_bytes().get(..40).unwrap_or_default()));
        }),
        ("bytes that are no text", |host| drop(host.process.send_bytes(&[0xFF, 0xFE, 0x00, b'\n']))),
        ("a project that was not planned", |host| {
            let project_paths = vec![host.in_project("Other.csproj")];
            let solution_path = host.solution_file();
            host.respond(CreateProjectOutcome::Created { project_paths, solution_path, file_to_open: None, left_out_steps: Vec::new() });
        }),
        ("no solution although one was asked for", |host| {
            let project_paths = vec![host.project_file()];
            host.respond(CreateProjectOutcome::Created { project_paths, solution_path: None, file_to_open: None, left_out_steps: Vec::new() });
        }),
        ("a code file in the place of the solution", |host| {
            let (project_paths, solution_path) = (vec![host.project_file()], Some(host.in_project("Program.cs")));
            host.respond(CreateProjectOutcome::Created { project_paths, solution_path, file_to_open: None, left_out_steps: Vec::new() });
        }),
    ]
}

/// Begins the creation of `Gate` in the new solution `River`, for a person, and returns the host that is to create it.
///
/// # Errors
///
/// Returns why it did not begin.
fn asked(creation: &CreationShell) -> Result<CreatingHost, String> {
    creation.begin_gate(false, true)?;
    creation.creating_host()
}

/// Returns the text of the file `relative`.
fn text_of(creation: &CreationShell, relative: &str) -> Option<String> {
    fs::read_to_string(creation.shell.files.path(relative)).ok()
}

/// Covers NEWPROJ-045, NEWPROJ-087 and NEWPROJ-095: however the host breaks off, what it planned is taken away, what was there before stays, the solution and
/// its documents are as they were, and another creation can begin.
#[test]
fn new_project_when_the_host_breaks_off_should_take_away_what_was_planned_and_nothing_else() {
    let mut problems = Vec::new();
    for (case, end) in endings() {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.files.write("Shop/New/River/readme.md", "mine");
        let before = creation.shell.files.everything_below("Shop");
        let mut host = asked(&creation).expect("the host is asked to create");

        // Act
        host.plan_honestly();
        host.write();
        end(&mut host);
        drop(host);
        let ended = creation.ended();

        // Assert
        let after = creation.shell.files.everything_below("Shop");
        if ended["result"] != json!("failed") || after != before || !creation.is_untouched() || ended["keptFileCount"] != json!(0) {
            problems.push(format!("case: {case}: {ended}: {:?}", after.keys().collect::<Vec<_>>()));
        }
        assert!(creation.begin_gate(false, true).is_ok(), "case: {case}: another creation can begin");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-087: a host that says that it has created a project without a plan has broken off, and what it wrote stays, because it was never named.
#[test]
fn new_project_when_there_was_no_plan_should_take_nothing_away() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");

    // Act
    host.write();
    let outcome = host.created(Vec::new());
    host.respond(outcome);
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert!(creation.shell.files.path("Shop/New/River/Gate/Program.cs").exists(), "nobody knows whose file this is");
    assert!(creation.is_untouched());
}

/// Covers NEWPROJ-087 and NEWPROJ-095: a plan that names somebody's file, a folder that was there, or a way out of the project's folder. The creation breaks
/// off, and nothing that was there before is taken away.
#[test]
fn new_project_when_the_plan_names_a_wrong_place_should_take_nothing_away() {
    let cases = [
        ("a file outside", "Shop/App/App.csproj", false),
        ("a file beside the project", "Shop/New/River/readme.md", false),
        ("the solution file of the open solution", "Shop/Shop.slnx", false),
        ("a folder outside", "Outside/Empty", true),
        ("a folder that was there", "Shop/New/River", true),
    ];
    let mut problems = Vec::new();
    for (case, named, is_folder) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.files.write("Shop/New/River/readme.md", "mine");
        fs::create_dir_all(creation.shell.files.path("Outside/Empty")).expect("the folder can be made");
        let mut host = asked(&creation).expect("the host is asked to create");
        let (mut files, mut folders) = (host.files(), host.folders());
        let wrong_list = if is_folder { &mut folders } else { &mut files };
        wrong_list.push(creation.path(named));
        let before = creation.shell.files.everything_below("");

        // Act
        host.plan(files, folders);
        host.write();
        let outcome = host.created(Vec::new());
        host.respond(outcome);
        drop(host);
        let ended = creation.ended();

        // Assert
        let after = creation.shell.files.everything_below("");
        let is_all_there = before.iter().all(|(path, content)| after.get(path) == Some(content));
        if ended["result"] != json!("failed") || !is_all_there || !creation.is_untouched() {
            problems.push(format!("case: {case}: everything is there: {is_all_there}: {ended}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-087: a planned path with a way up in it, which leads to somebody's file, never has that file taken away.
#[test]
fn new_project_when_the_plan_has_a_way_up_should_not_follow_it() {
    for way in ["../../../App/App.csproj", "Source/../../../../App/App.csproj"] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let mut host = asked(&creation).expect("the host is asked to create");
        let mut files = host.files();
        files.push(host.in_project(way));
        let folders = host.folders();

        // Act
        host.plan(files, folders);
        host.write();
        drop(host);
        let ended = creation.ended();

        // Assert
        assert_eq!(ended["result"], json!("failed"), "case: {way}: {ended}");
        assert!(creation.shell.files.path("Shop/App/App.csproj").exists(), "case: {way}: the file of the user is gone");
    }
}

/// Covers NEWPROJ-045 and NEWPROJ-095: somebody puts files into the new folders while the host works. They stay, with the folders in which they are, and
/// everything else goes.
#[test]
fn new_project_when_somebody_adds_files_meanwhile_should_keep_them() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");
    host.plan_honestly();
    host.write();

    // Act
    creation.shell.files.write("Shop/New/River/Gate/Source/mine.txt", "mine");
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert_eq!(text_of(&creation, "Shop/New/River/Gate/Source/mine.txt").as_deref(), Some("mine"));
    let left = creation.below("Shop/New");
    assert_eq!(left.iter().filter(|path| path.contains('.')).count(), 1, "only that file is left: {left:?}");
}

/// Covers NEWPROJ-095: the solution file cannot be written after the host has created everything. A planned file that another program changed by then, and one
/// with unsaved changes in an editor, stay and are named; the others go.
#[test]
fn add_new_project_when_a_planned_file_was_changed_meanwhile_should_keep_and_name_it() {
    for is_in_an_editor in [false, true] {
        // Arrange
        let creation = CreationShell::with_patience().expect("the shell can be set up");
        creation.begin_gate(false, false).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");
        host.create();
        set_read_only(&creation, true).expect("the test owns the file");
        creation.settle();
        let changed = creation.path("Shop/New/Gate/Program.cs");

        // Act
        if is_in_an_editor {
            creation.shell.run("file.open-file", &[("path", &changed)]);
            creation.shell.run("editor.insert-text", &[("path", &changed), ("text", "mine")]);
        } else {
            write_file(&changed, "mine");
        }
        drop(host);
        let ended = creation.ended();

        // Assert
        set_read_only(&creation, false).expect("the test owns the file");
        let case = format!("in an editor: {is_in_an_editor}");
        assert_eq!((&ended["result"], creation.shell.solution_text().as_str()), (&json!("failed"), SOLUTION), "case: {case}: {ended}");
        assert_eq!((&ended["keptFiles"], &ended["keptFileCount"]), (&json!([changed]), &json!(1)), "case: {case}");
        assert!(ended["message"].as_str().unwrap_or_default().contains('1'), "case: {case}: the message says how many stayed: {ended}");
        assert!(Path::new(&changed).exists() && !Path::new(&creation.path("Shop/New/Gate/Gate.csproj")).exists(), "case: {case}");
        assert!(is_in_an_editor || text_of(&creation, "Shop/New/Gate/Program.cs").as_deref() == Some("mine"), "case: {case}");
    }
}

/// Protects the solution file of `creation` from being written when `is_read_only` says so, and takes that back otherwise.
///
/// # Errors
///
/// Returns what the disk said.
fn set_read_only(creation: &CreationShell, is_read_only: bool) -> io::Result<()> {
    let path = creation.shell.files.solution_path();
    let mut permissions = fs::metadata(&path)?.permissions();
    permissions.set_readonly(is_read_only);
    fs::set_permissions(&path, permissions)
}

/// Covers NEWPROJ-095: while the host works, a folder that it has made, or one on the way to the project, is replaced by a link to somebody's folder that has
/// files of the same names. Nothing behind the link is taken away, for a person as for an agent.
#[test]
fn new_project_when_a_link_was_put_in_the_way_should_take_nothing_away_behind_it() {
    let mut problems = Vec::new();
    for (link, inside) in [("Shop/New/River/Gate/Source", ""), ("Shop/New/River/Gate", ""), ("Shop/New/River", "Gate/"), ("Shop/New", "River/Gate/")] {
        for is_an_agents in [false, true] {
            // Arrange
            let creation = CreationShell::new().expect("the shell can be set up");
            for name in ["Part.cs", "Program.cs", "Gate.csproj", "Source/Part.cs"] {
                creation.shell.files.write(&format!("Outside/Mine/{inside}{name}"), "mine");
            }
            for name in ["River.slnx", "River/River.slnx"] {
                creation.shell.files.write(&format!("Outside/Mine/{name}"), "mine");
            }
            let before = creation.shell.files.everything_below("Outside");
            creation.begin_gate(is_an_agents, true).expect("the creation starts");
            let mut host = creation.creating_host().expect("the host is asked to create");
            host.plan_honestly();
            host.write();
            creation.settle();

            // Act
            fs::remove_dir_all(creation.shell.files.path(link)).expect("the folder can be removed");
            creation.shell.files.link_folder(link, "Outside/Mine");
            drop(host);
            let ended = creation.ended();

            // Assert
            let after = creation.shell.files.everything_below("Outside");
            if ended["result"] != json!("failed") || after != before {
                let gone: Vec<&String> = before.keys().filter(|path| !after.contains_key(*path)).collect();
                problems.push(format!("case: {link}, an agent's: {is_an_agents}: {ended}: gone: {gone:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-095: a planned file whose place has become a folder with something in it stays, and so does what is in it.
#[test]
fn new_project_when_a_folder_stands_at_a_planned_file_should_keep_it() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");
    host.plan_honestly();

    // Act
    creation.shell.files.write("Shop/New/River/Gate/Program.cs/mine.txt", "mine");
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert_eq!(text_of(&creation, "Shop/New/River/Gate/Program.cs/mine.txt").as_deref(), Some("mine"));
}

/// Covers NEWPROJ-095: the taking away waits for the end of the host, so what it writes after its response goes as well, and nothing goes before.
#[test]
fn new_project_when_the_host_writes_after_its_response_should_wait_for_its_end() {
    // Arrange
    let creation = CreationShell::with_patience().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");
    host.plan_honestly();

    // Act
    host.respond(CreateProjectOutcome::Failed { message: "the disk is full".to_owned() });
    creation.settle();
    let while_it_runs = creation.last("result");
    host.write();
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!((&while_it_runs, &ended["result"]), (&json!("running"), &json!("failed")), "{ended}");
    assert!(!creation.shell.files.path("Shop/New").exists(), "{:?}", creation.below("Shop/New"));
}

/// Covers NEWPROJ-087: messages about other requests, before and after the plan, change nothing, and the creation succeeds.
#[test]
fn new_project_when_messages_are_about_other_requests_should_leave_them_out() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");
    let other = RequestId::new(991);
    let plan = ProjectCreationPlannedNotification { request_id: other, files: vec![creation.path("Shop/App/App.csproj")], folders: Vec::new() };
    let failed = CreateProjectResponse { request_id: other, outcome: CreateProjectOutcome::Failed { message: "no".to_owned() } };

    // Act
    host.say(&MessageFromHost::ProjectCreationPlannedNotification(plan));
    host.plan_honestly();
    host.say(&MessageFromHost::CreateProjectResponse(failed));
    host.write();
    let outcome = host.created(Vec::new());
    host.respond(outcome);
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], succeeded(), "{ended}");
}

/// The moments at which a creation is cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// Before the first host is ready.
    Beginning,
    /// While the kinds are listed.
    Listing,
    /// While the question about unsaved work is open.
    Asking,
    /// Before the second host is ready.
    Starting,
    /// Before the plan.
    Requested,
    /// After the plan, with half of the files there.
    Writing,
    /// The host has written everything and does not answer the cancellation.
    Hanging,
    /// The host has written everything and says so after the cancellation.
    TooLateForTheHost,
}

/// Covers NEWPROJ-086 and NEWPROJ-096: cancelled at each moment, the creation ends as cancelled, nothing of it is left, and the open solution is as it was.
#[test]
fn cancel_when_a_creation_goes_on_should_leave_nothing_at_any_moment() {
    use Moment::{Asking, Beginning, Hanging, Listing, Requested, Starting, TooLateForTheHost, Writing};
    let mut problems = Vec::new();
    for moment in [Beginning, Listing, Asking, Starting, Requested, Writing, Hanging, TooLateForTheHost] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        if moment == Asking {
            creation.shell.change_solution_file(Ok(SOLUTION));
        }
        let before = creation.shell.files.everything_below("Shop");
        creation.begin_gate(false, true).expect("the creation starts");
        let mut hosts = Vec::new();
        let mut creating = None;
        match moment {
            Beginning => hosts.push(creation.next_silent_host().expect("a host is started")),
            Listing => hosts.push(creation.listing_host().expect("the kinds are asked for").0),
            Asking => {
                creation.tell_kinds().expect("the kinds are asked for");
                assert!(creation.wait_for_question().is_some(), "the person is asked");
            }
            Starting => {
                creation.tell_kinds().expect("the kinds are asked for");
                hosts.push(creation.next_silent_host().expect("a second host is started"));
            }
            Requested | Writing | Hanging | TooLateForTheHost => creating = Some(creation.creating_host().expect("the host is asked to create")),
        }
        if let Some(host) = creating.as_mut().filter(|_| moment != Requested) {
            host.plan_honestly();
            if moment == Writing {
                write_file(&host.project_file(), "half");
            } else {
                host.write();
            }
            creation.settle();
        }

        // Act
        let outcome = creation.run(false, CANCEL, &[]);
        creation.settle();
        let is_told = creating.as_mut().is_none_or(CreatingHost::is_cancelled);
        if let Some(mut host) = creating.take() {
            match moment {
                TooLateForTheHost => {
                    let created = host.created(Vec::new());
                    host.respond(created);
                }
                Hanging => hosts.push(host.process),
                Beginning | Listing | Asking | Starting | Requested | Writing => host.respond(CreateProjectOutcome::Cancelled),
            }
        }
        let ended = creation.ended();

        // Assert
        let after = creation.shell.files.everything_below("Shop");
        let is_right = failure(&outcome).is_empty() && is_told && ended["result"] == json!("cancelled") && after == before && creation.is_untouched();
        if !is_right || creation.shell.question().is_some() {
            problems.push(format!("{moment:?}: {outcome:?}, the host was told: {is_told}: {ended}: {:?}", after.keys().collect::<Vec<_>>()));
        }
        assert!(moment == Asking || creation.begin_gate(false, true).is_ok(), "{moment:?}: another creation can begin");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-096: with nothing to cancel the command says so, and a creation that is over stays as it ended.
#[test]
fn cancel_when_nothing_goes_on_should_fail_and_change_nothing() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");

    // Act
    let at_first = creation.run(false, CANCEL, &[]);
    let mut host = asked(&creation).expect("the host is asked to create");
    host.create();
    creation.ended();
    let afterwards = creation.run(false, CANCEL, &[]);
    let listing = creation.run(false, CANCEL, &[("listing", "true")]);

    // Assert
    assert!([&at_first, &afterwards, &listing].iter().all(|outcome| !failure(outcome).is_empty()), "{at_first:?} {afterwards:?} {listing:?}");
    assert_eq!(creation.last("result"), succeeded());
    assert!(creation.shell.files.path("Shop/New/River/Gate/Program.cs").exists());
}

/// Covers NEWPROJ-091 and NEWPROJ-096: a listing is cancelled apart from a creation, which goes on.
#[test]
fn cancel_when_a_listing_and_a_creation_go_on_should_cancel_the_one_that_is_meant() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let mut host = asked(&creation).expect("the host is asked to create");
    creation.begin(false, LIST_KINDS, &[]).expect("the listing starts");
    let _listing = creation.listing_host().expect("the kinds are asked for");

    // Act
    let outcome = creation.run(false, CANCEL, &[("listing", "true")]);
    creation.settle();
    let states: [Value; 2] = [creation.shell.state(KINDS)["result"].clone(), creation.last("result")];
    host.create();
    let ended = creation.ended();

    // Assert
    assert_eq!(failure(&outcome), "");
    assert_eq!(states, [json!("cancelled"), json!("running")]);
    assert_eq!(ended["result"], succeeded(), "{ended}");
}

/// Covers NEWPROJ-044 and NEWPROJ-095: the solution file of the open solution cannot be written from the beginning. Nothing is created at all.
#[test]
fn add_new_project_when_the_solution_file_is_write_protected_should_create_nothing() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    set_read_only(&creation, true).expect("the test owns the file");

    // Act
    creation.begin_gate(false, false).expect("the creation starts");
    let ended = creation.ended();
    let has_started_no_host = creation.starts_no_host();

    // Assert
    set_read_only(&creation, false).expect("the test owns the file");
    assert!(has_started_no_host && ended["result"] == json!("failed"), "{ended}");
    assert!(ended["message"].as_str().unwrap_or_default().contains("Shop.slnx"), "{ended}");
    assert!(!creation.shell.files.path("Shop/New").exists());
}
