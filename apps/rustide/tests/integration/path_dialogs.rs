//! Integration tests for what becomes of the file or folder that the user chooses in the operating system's dialog: File > Open > File... and
//! Project/Solution..., and "..." of Find and Replace (EDITOR-079, FILECMD-015, MENUBAR-022, FINDFILES-081). gpui's test platform answers, so no dialog opens.
//! What happens when a dialog cannot be opened is in `dialogs_that_fail.rs`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::PathPromptOptions;
use rustide_user_interface::{LanguageHost, SolutionService, StatusMessage};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// File > Open > File...
const OPEN_FILE: &str = "file.open-file";

/// File > Open > Project/Solution...
const OPEN_SOLUTION: &str = "file.open-project-solution";

/// "..." of Find and Replace.
const CHOOSE_FOLDERS: &str = "find-in-files.choose-folders";

/// More questions than it takes until Rustide gives up starting a language host that is not there.
const MOST_STARTS: usize = 100;

/// What the status bar says before a step that may change it.
const UNTOUCHED: &str = "nothing has changed this message";

/// Runs `command`, answers the dialog that it opens with `chosen`, and returns what the dialog asked for: files, folders, and several of them.
///
/// # Panics
///
/// Panics when no dialog is open, which makes the test fail.
fn choose(shell: &EditShell, command: &'static str, chosen: Option<Vec<PathBuf>>) -> (bool, bool, bool) {
    shell.run(command, &[]);
    assert!(shell.context.did_prompt_for_paths(), "{command} opens no dialog");
    let mut asked = (false, false, false);
    shell.context.simulate_path_prompt_response(|options: &PathPromptOptions| {
        asked = (options.files, options.directories, options.multiple);
        chosen
    });
    shell.settle();
    assert!(!shell.context.did_prompt_for_paths(), "{command} asks again");
    asked
}

/// Writes `text` to the file `name` in the folder of `shell` and returns its path.
///
/// # Errors
///
/// Returns why the file could not be written.
fn written(shell: &EditShell, name: &str, text: &str) -> Result<PathBuf, io::Error> {
    let path = shell.folder().join(name);
    fs::write(&path, text)?;
    Ok(path)
}

/// Returns the paths of the open documents, and that of the active one.
fn documents(shell: &EditShell) -> (Vec<Value>, Value) {
    let state = shell.state("shell.documents");
    let all = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    (all.iter().filter_map(|document| document.get("path").cloned()).collect(), state.get("active").cloned().unwrap_or_default())
}

/// Returns the text of the first row of the Solution Explorer, which names the solution.
fn solution_row(shell: &EditShell) -> String {
    shell.state("solution-explorer.tree").pointer("/rows/0").map_or_default(Value::to_string)
}

/// Waits until the solution that is being opened has loaded. Returns at once when none is.
fn wait_for_solution(shell: &EditShell) {
    let (signal, loaded) = async_channel::bounded::<()>(1);
    let solution = shell.workbench.solution.clone();
    let _subscription = shell.context.update(|app| {
        app.observe(&solution, move |service, observer_app| {
            let current: &SolutionService = service.read(observer_app);
            if !current.is_loading() {
                signal.close();
            }
        })
    });
    if shell.context.read(|app| solution.read(app).is_loading()) {
        shell.context.executor().allow_parking();
        let _closed = shell.context.foreground_executor().block_test(loaded.recv());
    }
    shell.settle();
}

/// Waits until Rustide has given up starting the language host, which the tests do not have. Until then the status bar can say at any time that it stopped, as
/// it is started on a thread of its own. Afterwards nothing starts it but a solution that is opened.
///
/// # Errors
///
/// Returns that there is no client of a language host, or that Rustide does not give up.
fn wait_for_the_end_of_the_language_host(shell: &EditShell) -> Result<(), &'static str> {
    let host = shell.context.read(LanguageHost::client).ok_or("the workbench has no language host")?;
    shell.context.executor().allow_parking();
    let has_given_up = (0..MOST_STARTS).any(|_| {
        let answer = shell.context.foreground_executor().block_test(host.evaluate_project(shell.folder(), &shell.folder().join("Missing.csproj")));
        answer.is_err_and(|error| error.to_string().contains("no longer started"))
    });
    shell.settle();
    has_given_up.then_some(()).ok_or("the language host is still started")
}

/// Covers EDITOR-079 and FILECMD-015: the dialog asks for one file. The chosen one opens in a new tab, which is active, and one that is open already only gets
/// its tab activated.
#[test]
fn open_file_when_a_file_is_chosen_should_open_it_in_the_active_tab() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let first = shell.open("First.txt", "the first\n").expect("the file opens");
    let chosen = written(&shell, "Chosen.txt", "the chosen one\n").expect("the folder is writable");

    // Act
    let asked = choose(&shell, OPEN_FILE, Some(vec![chosen.clone()]));
    let (after_new, text) = (documents(&shell), shell.text());
    choose(&shell, OPEN_FILE, Some(vec![PathBuf::from(&first)]));
    let after_open_one = documents(&shell);

    // Assert
    assert_eq!(asked, (true, false, false));
    let all = vec![json!(first), json!(chosen.to_string_lossy())];
    assert_eq!((after_new, text), ((all.clone(), json!(chosen.to_string_lossy())), "the chosen one\n".to_owned()));
    assert_eq!(after_open_one, (all, json!(first)));
}

/// Covers MENUBAR-022 for Project/Solution...: the dialog asks for one file, and the chosen solution takes the place of the open one.
#[test]
fn open_project_solution_when_a_solution_is_chosen_should_open_it() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let chosen = written(&shell, "Chosen.slnx", "<Solution />").expect("the folder is writable");
    let before = solution_row(&shell);

    // Act
    let asked = choose(&shell, OPEN_SOLUTION, Some(vec![chosen]));
    wait_for_solution(&shell);

    // Assert
    let after = solution_row(&shell);
    assert_eq!(asked, (true, false, false));
    assert!(before.contains("Sample") && !before.contains("Chosen"), "{before}");
    assert!(after.contains("Chosen") && !after.contains("Sample"), "{after}");
}

/// Covers FINDFILES-081: the dialog asks for one folder. The first one takes the place of "Entire solution", the next one is added, and nothing is searched.
#[test]
fn choose_folders_when_folders_are_chosen_should_look_in_them() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let folders = ["One", "Two"].map(|name| shell.folder().join(name));
    for folder in &folders {
        fs::create_dir_all(folder).expect("the folder is writable");
    }
    shell.run("find-in-files.set-choice", &[("choice", "lookIn"), ("value", "entire-solution")]);
    let look_in = || shell.state("find-in-files.search").get("lookIn").cloned().unwrap_or_default();

    // Act
    let asked = choose(&shell, CHOOSE_FOLDERS, Some(vec![folders[0].clone()]));
    let after_first = look_in();
    choose(&shell, CHOOSE_FOLDERS, Some(vec![folders[1].clone()]));

    // Assert
    let [one, two] = folders.each_ref().map(|folder: &PathBuf| Path::display(folder).to_string());
    assert_eq!(asked, (false, true, false));
    assert_eq!((after_first, look_in()), (json!(one), json!(format!("{one};{two}"))));
    assert_eq!(shell.state("find-in-files.results").get("search"), Some(&Value::Null));
}

/// Covers FINDFILES-081 and EDITOR-079: a dialog that is closed without a choice changes nothing and says nothing.
#[test]
fn run_when_nothing_is_chosen_should_change_nothing_and_say_nothing() {
    for command in [OPEN_FILE, OPEN_SOLUTION, CHOOSE_FOLDERS] {
        for nothing in [None, Some(Vec::new())] {
            // Arrange
            let shell = EditShell::new().expect("the workbench opens");
            shell.open("Notes.txt", "the document\n").expect("the file opens");
            wait_for_the_end_of_the_language_host(&shell).expect("the language host ends");
            let everything = || ["shell.documents", "solution-explorer.tree", "find-in-files.search"].map(|state| shell.state(state));
            let before = everything();
            shell.context.update(|app| StatusMessage::set(app, UNTOUCHED));

            // Act
            choose(&shell, command, nothing.clone());

            // Assert
            assert_eq!(everything(), before, "{command}, {nothing:?}");
            assert_eq!(shell.context.read(StatusMessage::text), UNTOUCHED, "{command}, {nothing:?}");
        }
    }
}
