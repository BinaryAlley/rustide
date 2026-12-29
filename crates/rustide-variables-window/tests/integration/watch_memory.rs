//! Integration tests for the watches that a solution keeps (VARIABLES-090, VARIABLES-119, VARIABLES-129, SOLSTATE-011).

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionState, StatusMessage};
use rustide_workspace::{RememberedWatches, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::{
    variables_shell::text_in,
    watch_shell::{SECOND_WATCH, WATCH, WatchShell},
};

/// Returns a Rustide that remembers things with the key of `files`, without a solution.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn remembering(files: &SolutionOnDisk) -> Result<WatchShell, String> {
    let watched = WatchShell::new()?;
    watched.shell.context.update(|app| SolutionState::start(app, Some(files.key_folder())));
    Ok(watched)
}

/// Returns the expressions that are remembered for `files`, window by window.
fn remembered(files: &SolutionOnDisk) -> [Vec<String>; 4] {
    RememberedWatches::read(&files.state_folder()).unwrap_or_default().windows
}

/// Covers VARIABLES-090 and VARIABLES-129: the watches of a solution are there again after a restart, in their windows and their order, and are gone with it.
#[test]
fn open_when_the_solution_had_watches_should_bring_them_back() {
    // Arrange
    let files = SolutionOnDisk::new();
    let first = remembering(&files).expect("the shell can be set up");
    first.shell.open_solution(&files);
    for (expression, window) in [("total", "watch-1"), ("basket.Take()", "watch-1"), ("weight", "watch-2"), ("gone", "watch-1")] {
        first.shell.run("watch.add", &[("expression", expression), ("window", window)]);
    }
    first.run_on_row("watch.remove", "gone");
    drop(first);

    // Act
    let second = remembering(&files).expect("the shell can be set up");
    let before = second.names();
    second.shell.open_solution(&files);
    let (after, elsewhere) = (second.names(), second.shell.names(SECOND_WATCH));
    second.shell.close_solution();

    // Assert
    assert_eq!((before, after, elsewhere), (Vec::new(), vec!["total".to_owned(), "basket.Take()".to_owned()], vec!["weight".to_owned()]));
    assert_eq!((second.names(), remembered(&files)[0].len()), (Vec::new(), 2));
}

/// Covers VARIABLES-129: what is added before the stored ones are read comes after them, and nothing is lost.
#[test]
fn add_when_the_stored_watches_are_still_read_should_come_after_them() {
    // Arrange
    let files = SolutionOnDisk::new();
    RememberedWatches { windows: [vec!["stored".to_owned()], Vec::new(), Vec::new(), Vec::new()] }.write(&files.state_folder()).expect("it can be written");
    let watched = remembering(&files).expect("the shell can be set up");

    // Act
    watched.shell.begin_opening(&files);
    let is_known = || watched.shell.context.update(|app| SolutionState::folder(app).is_some());
    while !is_known() {
        assert!(watched.shell.context.executor().tick(), "the solution opens");
    }
    let before = watched.names();
    let at_once = watched.shell.run("watch.add", &[("expression", "added"), ("window", "watch-1")]);

    // Assert
    watched.shell.context.run_until_parked();
    assert_eq!((before, at_once), (Vec::new(), CommandOutcome::Completed));
    assert_eq!(watched.names(), ["stored", "added"]);
    assert_eq!(remembered(&files), [vec!["stored".to_owned(), "added".to_owned()], Vec::new(), Vec::new(), Vec::new()]);
}

/// Covers VARIABLES-119 and SOLSTATE-005: a damaged file and one with too many watches do no harm, and what is added then is kept.
#[test]
fn open_when_the_stored_watches_are_damaged_should_take_what_makes_sense() {
    let many: Vec<_> = (0..1_005).map(|number| json!({ "window": 1, "expression": number.to_string() })).collect();
    let mixed = json!([{ "window": 9, "expression": "a" }, { "window": 1 }, 7, { "window": 1, "expression": "good" }]);
    let cases = [
        ("cut off", b"{\"kind\":\"watches\",\"format\":1,\"watches\":[{\"wind".to_vec(), 0),
        ("entries without sense", json!({ "kind": "watches", "format": 1, "watches": mixed }).to_string().into_bytes(), 1),
        ("too many", json!({ "kind": "watches", "format": 1, "watches": many }).to_string().into_bytes(), 1_000),
    ];
    for (case, content, count) in cases {
        // Arrange
        let files = SolutionOnDisk::new();
        files.remember("watches.json", &content);
        let watched = remembering(&files).expect("the shell can be set up");

        // Act
        watched.shell.open_solution(&files);

        // Assert
        assert_eq!(watched.shell.state(WATCH).get("rowCount"), Some(&json!(count)), "{case}");
        let added = watched.shell.run("watch.add", &[("expression", "added"), ("window", "watch-2")]);
        assert_eq!((added, remembered(&files)[1].len()), (CommandOutcome::Completed, 1), "{case}");
    }
}

/// Covers VARIABLES-090 and VARIABLES-116: a stored watch is evaluated at the first pause, but not one with effects.
#[test]
fn pause_when_the_watches_were_stored_should_evaluate_only_those_without_effects() {
    // Arrange
    let files = SolutionOnDisk::new();
    let stored = RememberedWatches { windows: [vec!["total".to_owned(), "basket.Take()".to_owned()], Vec::new(), Vec::new(), Vec::new()] };
    stored.write(&files.state_folder()).expect("it can be written");
    let watched = remembering(&files).expect("the shell can be set up");
    watched.knows_variable("total", &["4"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.shell.open_solution(&files);
    let program = watched.shell.begin().expect("the program runs");

    // Act
    watched.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!(text_in(&watched.row("total"), "value"), "4");
    assert!(watched.value_of("basket.Take()").0.contains("can change the program"));
}

/// Covers VARIABLES-139: when the stored watches do not all fit beside what was added meanwhile, the status bar says how many were left out, and what the user
/// has just added stays.
#[test]
fn open_when_the_stored_watches_do_not_fit_any_more_should_say_how_many_are_left_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    let many = (0..1_000).map(|number| number.to_string()).collect();
    RememberedWatches { windows: [many, Vec::new(), Vec::new(), Vec::new()] }.write(&files.state_folder()).expect("it can be written");
    let watched = remembering(&files).expect("the shell can be set up");
    watched.shell.begin_opening(&files);
    while !watched.shell.context.update(|app| SolutionState::folder(app).is_some()) {
        assert!(watched.shell.context.executor().tick(), "the solution opens");
    }

    // Act
    for expression in ["first", "second"] {
        let arguments = CommandArguments::default().with("expression", expression).with("window", "watch-1");
        watched.shell.context.update(|app| CommandDispatcher::run(CommandId::new("watch.add"), &arguments, app));
    }
    watched.shell.context.run_until_parked();

    // Assert
    let kept = &remembered(&files)[0];
    let told = watched.shell.context.read(StatusMessage::text).to_string();
    assert_eq!((kept.len(), kept.iter().rev().take(2).map(String::as_str).collect::<Vec<_>>()), (1_000, vec!["second", "first"]));
    assert!(told.contains("2 watches"), "{told}");
}
