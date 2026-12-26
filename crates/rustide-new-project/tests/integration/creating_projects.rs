//! Integration tests for creating a project without the dialog: what the host is asked for, what is there afterwards, and what is asked before
//! (specs/shell/new-project.md, NEWPROJ-023, NEWPROJ-040 to NEWPROJ-046, NEWPROJ-060, NEWPROJ-089, NEWPROJ-093 and NEWPROJ-094).

use std::{collections::BTreeSet, fs, path::Path};

use rustide_commands::CommandOrigin;
use rustide_host_protocol::{ChosenProjectOption, CreateProjectOutcome, CreationRefusal, LeftOutStep, MissingOffer, NewSolution};
use rustide_user_interface::{SolutionBuildEvent, SolutionBuilds, SolutionService};
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, CREATIONS, CreationShell, NEW, listed},
    new_project_shell::{ADD_EXISTING, SOLUTION, failure, succeeded},
};

/// The kind of the question before a solution with unsaved work closes (RECENTSLN-009).
const CLOSING: &str = "documents.save-changes-before-closing-solution";

/// The kind of the question before a solution file with unsaved edits is written (FILEOP-094).
const SAVE_SOLUTION_FILE: &str = "new-project.save-solution-file";

/// Covers NEWPROJ-023, NEWPROJ-081, NEWPROJ-083, NEWPROJ-089 and NEWPROJ-094: the kinds are asked for the project's folder, and the request to create has the
/// kind, the names, the folders of the table and the options, all of them as plain full paths.
#[test]
fn new_project_when_everything_is_given_should_ask_the_host_for_exactly_that() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let location = creation.path("Shop/New");
    let pairs = [
        ("kind", "Console"),
        ("language", "c#"),
        ("framework", "net10.0"),
        ("name", "Gate"),
        ("location", location.as_str()),
        ("options", "Warm=true\n\nDepth=a=b"),
        ("solutionName", "River"),
    ];

    // Act
    creation.begin(false, NEW, &pairs).expect("the creation starts");
    let asked = creation.tell_kinds().expect("the kinds are asked for");
    let host = creation.asked_to_create().expect("the host is asked to create");

    // Assert
    let folder = creation.path("Shop/New/River/Gate");
    assert_eq!((asked.folder.as_str(), asked.user_settings_folder), (folder.as_str(), Some(creation.path("Settings"))));
    let request = host.request;
    assert_eq!((request.group.as_str(), request.language.as_deref(), request.framework.as_deref()), ("River.Console", Some("C#"), Some("net10.0")));
    assert_eq!((request.project_name.as_str(), request.project_folder.as_str()), ("Gate", folder.as_str()));
    let option = |name: &str, value: &str| ChosenProjectOption { name: name.to_owned(), value: value.to_owned() };
    assert_eq!(request.options, [option("Warm", "true"), option("Depth", "a=b")]);
    assert_eq!(request.solution, Some(NewSolution { name: "River".to_owned(), folder: creation.path("Shop/New/River") }));
    assert_eq!((request.cache_folder, request.user_settings_folder), (creation.path("Cache"), Some(creation.path("Settings"))));
}

/// Covers NEWPROJ-022, NEWPROJ-023, NEWPROJ-026 and NEWPROJ-089: what is left out follows from the rest, and the location of a project for the open solution
/// counts from its folder.
#[test]
fn new_project_when_things_are_left_out_should_follow_the_table_of_folders() {
    let cases = [
        ("the solution has the project's name", NEW, vec![("location", "Shop/New")], "Shop/New/Gate/Gate", Some(("Gate", "Shop/New/Gate"))),
        (
            "the same directory",
            NEW,
            vec![("location", "Shop/New"), ("sameDirectory", "true"), ("solutionName", "River")],
            "Shop/New/Gate",
            Some(("Gate", "Shop/New/Gate")),
        ),
        ("the folder of the open solution", ADD_NEW, Vec::new(), "Shop/Gate", None),
        ("a full path for the open solution", ADD_NEW, vec![("location", "Shop/New")], "Shop/New/Gate", None),
    ];
    for (case, id, more, folder, solution) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let more: Vec<(&str, String)> =
            more.into_iter().map(|(name, value)| (name, if name == "location" { creation.path(value) } else { value.to_owned() })).collect();
        let mut pairs = vec![("kind", "console"), ("name", "Gate")];
        pairs.extend(more.iter().map(|(name, value)| (*name, value.as_str())));

        // Act
        creation.begin(false, id, &pairs).expect("the creation starts");
        let request = creation.creating_host().expect("the host is asked to create").request;

        // Assert
        assert_eq!(request.project_folder, creation.path(folder), "case: {case}");
        let expected = solution.map(|(name, place)| NewSolution { name: name.to_owned(), folder: creation.path(place) });
        assert_eq!(request.solution, expected, "case: {case}");
        assert_eq!((request.language.as_deref(), request.framework, request.options), (Some("C#"), None, Vec::new()), "case: {case}: C# comes first");
    }
}

/// Covers NEWPROJ-087 and NEWPROJ-094: a location is sent as a plain path, however it is spelled, because a plan has only plain paths to compare with.
#[test]
fn new_project_when_the_location_is_spelled_differently_should_send_a_plain_path() {
    let mut spellings = vec!["New", "./New", "App/../New", "New/."];
    if cfg!(windows) {
        spellings.push(r"App\..\New\");
    }
    for spelling in spellings {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");

        // Act
        creation.begin(false, ADD_NEW, &[("kind", "console"), ("name", "Gate"), ("location", spelling)]).expect("the creation starts");
        let asked = creation.tell_kinds().expect("the kinds are asked for");
        let request = creation.asked_to_create().expect("the host is asked to create").request;

        // Assert
        let folder = creation.path("Shop/New/Gate");
        assert_eq!((asked.folder, request.project_folder), (folder.clone(), folder), "case: {spelling}");
    }
}

/// Covers NEWPROJ-042, NEWPROJ-043, NEWPROJ-044, NEWPROJ-089 and NEWPROJ-093: the project is in the solution file that the host made, the new solution is open
/// in the place of the old one, whose documents are closed, and the code file of the project is open.
#[test]
fn new_project_when_the_host_creates_it_should_open_the_new_solution() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let old = creation.shell.files.write("Shop/App/Old.cs", "class Old;");
    creation.shell.run("file.open-file", &[("path", &old.to_string_lossy())]);

    // Act
    creation.begin_gate(false, true).expect("the creation starts");
    let running = creation.last_creation();
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.create();
    let ended = creation.ended();

    // Assert
    assert_eq!((&running["result"], &running["name"], &running["kind"]), (&json!("running"), &json!("Gate"), &json!("console")), "{running}");
    assert_eq!(ended["result"], succeeded(), "{ended}");
    let solution = creation.path("Shop/New/River/River.slnx");
    assert_eq!((&ended["projectFolder"], &ended["solution"]), (&json!(creation.path("Shop/New/River/Gate")), &json!(solution)));
    assert_eq!((&ended["leftOutSteps"], &ended["keptFiles"], &ended["keptFileCount"]), (&json!([]), &json!([]), &json!(0)));
    assert_eq!(ended["message"], json!(creation.shell.status()), "the status bar says the same");
    assert!(fs::read_to_string(&solution).unwrap_or_default().contains("Path=\"Gate/Gate.csproj\""));
    assert_eq!(creation.open_solution().as_deref(), Some(Path::new(&solution)));
    assert_eq!((creation.shell.projects(), creation.documents()), (vec!["Gate".to_owned()], vec!["Program.cs".to_owned()]));
    assert_eq!(creation.shell.solution_text(), SOLUTION, "the solution before stays as it was");
}

/// Covers NEWPROJ-024, NEWPROJ-042 and NEWPROJ-094: without an open solution a new one can be created as well.
#[test]
fn new_project_when_no_solution_is_open_should_create_and_open_one() {
    // Arrange
    let creation = CreationShell::with_nothing_open().expect("the shell can be set up");

    // Act
    creation.begin_gate(false, true).expect("the creation starts");
    creation.creating_host().expect("the host is asked to create").create();
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], succeeded(), "{ended}");
    assert_eq!(creation.open_solution(), Some(creation.shell.files.path("Shop/New/River/River.slnx")));
}

/// Covers NEWPROJ-002, NEWPROJ-043, NEWPROJ-044 and NEWPROJ-089: the project goes into the open solution, in the solution folder that was named; everything
/// else in the file stays, and so do the open documents, after the new one (DOCWELL-004).
#[test]
fn add_new_project_when_the_host_creates_it_should_add_it_to_the_open_solution() {
    for (folder, expected) in [("", "  <Project Path=\"New/Gate/Gate.csproj\" />\n"), ("Tools", "    <Project Path=\"New/Gate/Gate.csproj\" />\n")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.open_the_solution_again();
        let old = creation.shell.files.write("Shop/App/Old.cs", "class Old;");
        creation.shell.run("file.open-file", &[("path", &old.to_string_lossy())]);

        // Act
        let pairs = [("kind", "console"), ("name", "Gate"), ("location", "New"), ("folder", folder)];
        creation.begin(false, ADD_NEW, &pairs).expect("the creation starts");
        creation.creating_host().expect("the host is asked to create").create();
        let ended = creation.ended();

        // Assert
        assert_eq!(ended["result"], succeeded(), "case: {folder:?}: {ended}");
        assert_eq!(ended["solution"], json!(creation.shell.files.solution_path()), "case: {folder:?}");
        let text = creation.shell.solution_text();
        assert!(text.contains(expected) && text.contains("<!-- kept -->") && text.contains("App/App.csproj"), "case: {folder:?}: {text}");
        assert_eq!(creation.shell.projects().into_iter().collect::<BTreeSet<_>>(), BTreeSet::from(["App".to_owned(), "Gate".to_owned()]), "case: {folder:?}");
        assert_eq!(creation.documents(), ["Program.cs", "Old.cs"], "case: {folder:?}: a new tab takes the first place");
    }
}

/// Covers NEWPROJ-060 and NEWPROJ-093: the steps that nobody does are in the state as the kind says them, and the message tells that there are some.
#[test]
fn new_project_when_the_kind_asks_for_a_step_should_say_that_it_was_left_out() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let step = LeftOutStep { description: Some("Runs setup.cmd".to_owned()), instructions: None };
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");

    // Act
    host.plan_honestly();
    host.write();
    let outcome = host.created(vec![step]);
    host.respond(outcome);
    let with_a_step = creation.ended();
    creation.begin(false, ADD_NEW, &[("kind", "console"), ("name", "Lake")]).expect("another creation starts");
    creation.creating_host().expect("the host is asked to create").create();
    let without = creation.ended();

    // Assert
    assert_eq!((&with_a_step["result"], &without["result"]), (&succeeded(), &succeeded()), "{with_a_step} {without}");
    assert_eq!(with_a_step["leftOutSteps"], json!([{ "description": "Runs setup.cmd", "instructions": null }]));
    let texts = [&with_a_step, &without].map(|state| state["message"].as_str().unwrap_or_default().to_owned());
    assert!(texts[0].contains("step") && !texts[1].contains("step"), "{texts:?}");
}

/// Covers NEWPROJ-029, NEWPROJ-061 and NEWPROJ-094: what is on the disk already ends the creation before any host is started, and stays as it is.
#[test]
fn new_project_when_something_is_there_already_should_fail_before_a_host_starts() {
    let cases = [
        ("a file in the project's folder", NEW, "Shop/New/River/Gate/notes.txt", false),
        ("a folder in the project's folder", NEW, "Shop/New/River/Gate/Empty/deep.txt", false),
        ("a file in the place of the project's folder", NEW, "Shop/New/River/Gate", false),
        ("a file in the place of the solution's folder", NEW, "Shop/New/River", false),
        ("a solution file", NEW, "Shop/New/River/River.slnx", false),
        ("a solution file in the older format", NEW, "Shop/New/River/River.sln", false),
        ("a file in the folder of the project to add", ADD_NEW, "Shop/New/Gate/notes.txt", false),
        ("another file beside the solution", NEW, "Shop/New/River/readme.md", true),
        ("another project beside the solution", NEW, "Shop/New/River/Lake/Lake.csproj", true),
    ];
    for (case, id, there, is_fine) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.files.write(there, "mine");
        let before = creation.shell.files.everything_below("Shop");

        // Act
        creation.begin_gate(false, id == NEW).expect("the creation starts");

        // Assert
        if is_fine {
            assert!(creation.creating_host().is_ok(), "case: {case}: {}", creation.last_creation());
            continue;
        }
        let ended = creation.ended();
        assert_eq!(ended["result"], json!("failed"), "case: {case}: {ended}");
        assert!(creation.starts_no_host(), "case: {case}: a host was started");
        assert_eq!(creation.shell.files.everything_below("Shop"), before, "case: {case}");
        let name = Path::new(there).file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let message = ended["message"].as_str().unwrap_or_default();
        assert!(message.contains("Gate") || message.contains("River") || message.contains(&name), "case: {case}: {message}");
    }
}

/// Covers NEWPROJ-029: an empty folder with the project's name does not matter, and it is not taken away when the creation fails (NEWPROJ-095).
#[test]
fn new_project_when_its_folder_is_empty_should_use_it_and_keep_it() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    fs::create_dir_all(creation.shell.files.path("Shop/New/River/Gate")).expect("the folder can be made");
    let before = creation.below("Shop/New");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");

    // Act
    host.plan_honestly();
    host.write();
    host.respond(CreateProjectOutcome::Failed { message: "the disk is full".to_owned() });
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert_eq!(creation.below("Shop/New"), before);
}

/// Covers NEWPROJ-041, NEWPROJ-094 and RECENTSLN-009: unsaved work is asked about before the host creates anything. Cancel creates nothing; with the other
/// answers the new solution replaces the old one, and only Save writes what was unsaved.
#[test]
fn new_project_when_work_is_unsaved_should_ask_before_anything_is_created() {
    for (answer, result, save_count) in [("cancel", "cancelled", 0), ("save", "succeeded", 1), ("dont-save", "succeeded", 0)] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let saved = creation.shell.change_solution_file(Ok(SOLUTION));
        creation.begin_gate(false, true).expect("the creation starts");
        creation.tell_kinds().expect("the kinds are asked for");

        // Act
        let question = creation.wait_for_question();
        let asks_no_host_meanwhile = creation.starts_no_host();
        creation.answer(CommandOrigin::User, answer);
        if result == "succeeded" {
            creation.asked_to_create().expect("the host is asked to create").create();
        }
        let ended = creation.ended();

        // Assert
        assert_eq!((question.as_deref(), asks_no_host_meanwhile), (Some(CLOSING), true), "case: {answer}");
        assert_eq!((&ended["result"], *saved.borrow()), (&json!(result), save_count), "case: {answer}: {ended}");
        assert_eq!(creation.shell.files.path("Shop/New").exists(), result == "succeeded", "case: {answer}");
        assert_eq!(creation.is_untouched(), result != "succeeded", "case: {answer}");
        assert_eq!(creation.shell.question(), None, "case: {answer}");
    }
}

/// Covers NEWPROJ-094: "Don't Save" gives nothing up before the new solution opens. A creation that fails after it leaves the solution, its documents and the
/// unsaved work as they were.
#[test]
fn new_project_when_it_fails_after_dont_save_should_lose_nothing() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let old = creation.shell.files.write("Shop/App/Old.cs", "class Old;");
    creation.shell.run("file.open-file", &[("path", &old.to_string_lossy())]);
    let saved = creation.shell.change_solution_file(Ok(SOLUTION));
    creation.begin_gate(false, true).expect("the creation starts");
    creation.tell_kinds().expect("the kinds are asked for");
    creation.wait_for_question();
    creation.answer(CommandOrigin::User, "dont-save");
    let mut host = creation.asked_to_create().expect("the host is asked to create");

    // Act
    host.respond(CreateProjectOutcome::Failed { message: "the disk is full".to_owned() });
    let ended = creation.ended();
    let closing = creation.shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!(ended["result"], json!("failed"), "{ended}");
    assert_eq!((creation.is_untouched(), creation.documents()), (true, vec!["Old.cs".to_owned()]));
    assert_eq!(*saved.borrow(), 0);
    assert!(creation.shell.question().is_some(), "the work is still unsaved, so closing asks: {closing:?}");
}

/// Covers NEWPROJ-044, NEWPROJ-094, FILEOP-094 and FILEOP-095: unsaved edits of the open solution's file are asked about before anything is created, and what
/// cannot be saved ends the creation.
#[test]
fn add_new_project_when_the_solution_file_has_unsaved_edits_should_ask_before_anything_is_created() {
    for (saved, answer, result) in [(Ok(SOLUTION), "cancel", "cancelled"), (Ok(SOLUTION), "save", "succeeded"), (Err("the disk is full"), "save", "failed")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.shell.change_solution_file(saved);
        creation.begin_gate(false, false).expect("the creation starts");
        creation.tell_kinds().expect("the kinds are asked for");

        // Act
        let question = creation.wait_for_question();
        let asks_no_host_meanwhile = creation.starts_no_host();
        creation.answer(CommandOrigin::User, answer);
        if result == "succeeded" {
            creation.asked_to_create().expect("the host is asked to create").create();
        }
        let ended = creation.ended();

        // Assert
        let case = format!("saving: {saved:?}, {answer}");
        assert_eq!((question.as_deref(), asks_no_host_meanwhile), (Some(SAVE_SOLUTION_FILE), true), "case: {case}");
        assert_eq!(ended["result"], json!(result), "case: {case}: {ended}");
        assert_eq!(creation.shell.files.path("Shop/New").exists(), result == "succeeded", "case: {case}");
    }
}

/// Covers NEWPROJ-045, NEWPROJ-046, NEWPROJ-057, NEWPROJ-094 and NEWPROJ-100: each reason of a host becomes a sentence for the person that names what is wrong,
/// nothing is left, and another creation can begin.
#[test]
fn new_project_when_the_host_says_no_should_tell_a_person_why() {
    let global_json = "C:/Somewhere/global.json";
    let not_offered = |missing, name: &str| CreationRefusal::NotOffered {
        missing,
        name: name.to_owned(),
        sdk_version: "11.0.101".to_owned(),
        global_json_path: Some(global_json.to_owned()),
    };
    let cases: [(CreationRefusal, &[&str]); 9] = [
        (CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some(global_json.to_owned()) }, &["99.0.100", global_json]),
        (CreationRefusal::NoSdk { requested_version: None, global_json_path: None }, &[".NET SDK"]),
        (CreationRefusal::SdkBroughtAlong { global_json_path: global_json.to_owned() }, &["installed SDK", global_json]),
        (not_offered(MissingOffer::Framework, "net99.0"), &["net99.0", "11.0.101", global_json]),
        (not_offered(MissingOffer::Option, "Cold"), &["Cold", "11.0.101"]),
        (CreationRefusal::InvalidOptionValue { name: "Warm".to_owned() }, &["Warm"]),
        (CreationRefusal::MissingOption { name: "Depth".to_owned() }, &["Depth"]),
        (CreationRefusal::OutsideFolder { path: "C:/Elsewhere/a.cs".to_owned() }, &["C:/Elsewhere/a.cs"]),
        (CreationRefusal::AlreadyExists { path: "C:/There/a.cs".to_owned() }, &["C:/There/a.cs"]),
    ];
    let mut problems = Vec::new();
    for (reason, expected) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(false, true).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");

        // Act
        host.respond(CreateProjectOutcome::Refused { reason: reason.clone() });
        let ended = creation.ended();

        // Assert
        let message = ended["message"].as_str().unwrap_or_default();
        let is_told = expected.iter().all(|part| message.contains(part)) && message == creation.shell.status();
        if ended["result"] != json!("failed") || !is_told || !creation.is_untouched() || creation.shell.files.path("Shop/New").exists() {
            problems.push(format!("case: {reason:?}: {ended}"));
        }
        assert!(creation.begin_gate(false, true).is_ok(), "case: {reason:?}: another creation can begin");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-055, NEWPROJ-089 and NEWPROJ-094: a kind or a language that the SDK of the folder does not have ends the creation, with its name.
#[test]
fn new_project_when_the_kind_is_not_offered_should_name_it_and_create_nothing() {
    for (kind, language, expected) in [("lake", "", "lake"), ("console", "VB", "VB"), ("The kind console", "", "The kind console")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let location = creation.path("Shop/New");

        // Act
        creation.begin(false, NEW, &[("kind", kind), ("language", language), ("name", "Gate"), ("location", &location)]).expect("the creation starts");
        creation.tell_kinds().expect("the kinds are asked for");
        let ended = creation.ended();

        // Assert
        assert_eq!(ended["result"], json!("failed"), "case: {kind} {language}: {ended}");
        assert!(ended["message"].as_str().unwrap_or_default().contains(expected), "case: {kind} {language}: {ended}");
        assert!(creation.starts_no_host() && creation.is_untouched(), "case: {kind} {language}");
    }
}

/// Covers NEWPROJ-089: any short name of the kind means it, and a kind without C# is made in its first language.
#[test]
fn new_project_when_the_kind_has_several_names_or_no_csharp_should_find_it() {
    for (kind, group, language) in [("console-app", "River.Console", "C#"), ("SCRIPT", "River.Script", "F#")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let location = creation.path("Shop/New");

        // Act
        creation.begin(false, NEW, &[("kind", kind), ("name", "Gate"), ("location", &location)]).expect("the creation starts");
        let request = creation.creating_host().expect("the host is asked to create").request;

        // Assert
        assert_eq!((request.group.as_str(), request.language.as_deref()), (group, Some(language)), "case: {kind}");
        assert_eq!(creation.last("language"), json!(language), "case: {kind}");
    }
}

/// Covers NEWPROJ-066, NEWPROJ-075, NEWPROJ-090 and NEWPROJ-096: one creation goes on at a time, builds and additions wait for it, and everything is possible
/// again after it.
#[test]
fn new_project_when_another_creation_goes_on_should_be_refused_until_its_end() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");

    // Act
    let refused =
        [creation.begin_gate(false, true), creation.begin_gate(false, false), creation.begin(false, ADD_EXISTING, &[("path", "Library/Library.csproj")])];
    let held = creation.shell.context.read(SolutionBuilds::held_for);
    host.respond(CreateProjectOutcome::Failed { message: "no".to_owned() });
    creation.ended();

    // Assert
    assert!(refused.iter().all(Result::is_err), "{refused:?}");
    assert!(held.is_some(), "no build starts meanwhile");
    assert_eq!(creation.shell.context.read(SolutionBuilds::held_for), None);
    assert!(creation.shell.can_add());
    assert_eq!(creation.last("number"), json!(1), "what was refused has no number");
}

/// Covers NEWPROJ-075 and NEWPROJ-096: the open solution goes while a project for it is being created. Nothing is added to any solution, and what the host
/// wrote is taken away. A new solution does not mind.
#[test]
fn add_new_project_when_the_solution_is_closed_meanwhile_should_stop_and_clean_up() {
    for is_new_solution in [false, true] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(false, is_new_solution).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");
        host.plan_honestly();
        host.write();

        // Act
        creation.shell.context.update(|app| creation.shell.solution.update(app, SolutionService::close));
        creation.settle();
        let outcome = host.created(Vec::new());
        host.respond(outcome);
        drop(host);
        let ended = creation.ended();

        // Assert
        let expected = if is_new_solution { "succeeded" } else { "cancelled" };
        assert_eq!(ended["result"], json!(expected), "case: a new solution: {is_new_solution}: {ended}");
        assert_eq!(creation.shell.solution_text(), SOLUTION, "case: a new solution: {is_new_solution}");
        assert_eq!(creation.shell.files.path("Shop/New").exists(), is_new_solution, "case: a new solution: {is_new_solution}");
        assert_eq!(creation.open_solution().is_some(), is_new_solution, "case: a new solution: {is_new_solution}");
    }
}

/// Covers NEWPROJ-090: what is broken in the parameters is refused at once with a sentence about it. No host starts, nobody is asked, and nothing has a number.
#[test]
fn new_project_when_a_parameter_is_wrong_should_say_so_at_once() {
    let cases = [
        (NEW, vec![("name", "Gate"), ("location", "*")], "kind"),
        (NEW, vec![("kind", "console"), ("location", "*")], "name"),
        (NEW, vec![("kind", "console"), ("name", "Gate")], "location"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "New")], "location"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "")], "location"),
        (NEW, vec![("kind", "console"), ("name", ""), ("location", "*")], "name"),
        (NEW, vec![("kind", "console"), ("name", "Gate?"), ("location", "*")], "Gate?"),
        (NEW, vec![("kind", "console"), ("name", "a/b"), ("location", "*")], "a/b"),
        (NEW, vec![("kind", "console"), ("name", ".."), ("location", "*")], ".."),
        (NEW, vec![("kind", "console"), ("name", "CON"), ("location", "*")], "CON"),
        (NEW, vec![("kind", "console"), ("name", "Gate."), ("location", "*")], "Gate."),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "*"), ("solutionName", "a\\..\\b")], "b"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "*"), ("sameDirectory", "yes")], "sameDirectory"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "*"), ("options", "Warm")], "Warm"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "*"), ("options", "=true")], "=true"),
        (NEW, vec![("kind", "console"), ("name", "Gate"), ("location", "*"), ("options", "Warm=true\nWarm=false")], "Warm"),
        (ADD_NEW, vec![("kind", "console"), ("name", "App"), ("location", "New")], "App"),
        (ADD_NEW, vec![("kind", "console"), ("name", "Gate"), ("folder", "Gone")], "Gone"),
    ];
    let mut problems = Vec::new();
    for (id, pairs, expected) in cases {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let location = creation.path("Shop/New");
        let filled: Vec<(&str, &str)> = pairs.iter().map(|(name, value)| (*name, if *value == "*" { location.as_str() } else { *value })).collect();
        let before = creation.shell.state(CREATIONS);

        // Act
        let outcome = creation.run(false, id, &filled);

        // Assert
        let is_quiet = creation.starts_no_host() && creation.shell.question().is_none() && creation.shell.state(CREATIONS) == before;
        if !failure(&outcome).contains(expected) || !is_quiet {
            problems.push(format!("case: {id} {pairs:?}: {outcome:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-066 and NEWPROJ-090: a project cannot be added without a solution, and no project is created while a build runs.
#[test]
fn new_project_when_it_cannot_be_done_now_should_say_why() {
    // Arrange
    let nothing_open = CreationShell::with_nothing_open().expect("the shell can be set up");
    let building = CreationShell::new().expect("the shell can be set up");
    let started = SolutionBuildEvent::Started { number: 1 };
    building.shell.context.update(|app| SolutionBuilds::report(app, started));

    // Act
    let without_solution = nothing_open.begin(false, ADD_NEW, &[("kind", "console"), ("name", "Gate")]);
    let during_a_build = [building.begin_gate(false, true), building.begin_gate(false, false)];

    // Assert
    assert!(without_solution.as_ref().is_err_and(|reason| reason.contains("No solution is open")), "{without_solution:?}");
    assert!(during_a_build.iter().all(|outcome| outcome.as_ref().is_err_and(|reason| reason.contains("build"))), "{during_a_build:?}");
    assert!(nothing_open.starts_no_host() && building.starts_no_host());
}

/// Covers NEWPROJ-093 and LONGSTATE-020: the state is long and keeps the last twenty creations.
#[test]
fn creations_when_there_were_more_than_twenty_should_keep_the_last() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.files.write("Shop/New/River/River.slnx", "mine");

    // Act
    for _ in 0..22 {
        creation.begin_gate(false, true).expect("the creation starts");
        creation.ended();
    }
    let state = creation.shell.state(CREATIONS);

    // Assert
    let numbers: Vec<Value> = state["creations"].as_array().map_or_else(Vec::new, |all| all.iter().map(|one| one["number"].clone()).collect());
    assert_eq!(numbers, (3..=22).map(|number| json!(number)).collect::<Vec<_>>());
    assert_eq!((&state["creationCount"], &state["firstCreation"]), (&json!(20), &json!(0)));
}

/// Covers NEWPROJ-046 and NEWPROJ-094: a host that cannot be started, or that lists no kinds, ends the creation with the reason.
#[test]
fn new_project_when_the_kinds_cannot_be_listed_should_fail_with_the_reason() {
    // Arrange
    let without_host = CreationShell::new().expect("the shell can be set up");
    let without_kinds = CreationShell::new().expect("the shell can be set up");
    without_host.host.fail_next_starts(1);

    // Act
    without_host.begin_gate(false, true).expect("the creation starts");
    let not_started = without_host.ended();
    without_kinds.begin_gate(false, true).expect("the creation starts");
    let (mut host, request) = without_kinds.listing_host().expect("the kinds are asked for");
    drop(host.send(&listed(request.request_id, Vec::new())));
    let nothing_offered = without_kinds.ended();

    // Assert
    assert_eq!((&not_started["result"], &nothing_offered["result"]), (&json!("failed"), &json!("failed")), "{not_started} {nothing_offered}");
    assert!(not_started["message"].as_str().unwrap_or_default().contains("told to fail"), "{not_started}");
    assert!(nothing_offered["message"].as_str().unwrap_or_default().contains("console"), "{nothing_offered}");
    assert!(without_host.is_untouched() && without_kinds.is_untouched());
}
