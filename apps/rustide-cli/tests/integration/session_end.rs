//! Behavior tests of `rustide-cli` in a process of its own, as an agent starts it: what it says when its agent is gone (EXITING-021), and that the folders in
//! which it keeps things for itself are closed to that agent (SOLSTATE-006).

use std::{
    ffi::OsStr,
    fs,
    io::{self, BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    mcp_switch::{RUSTIDE_FOLDER, write_settings},
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{tool_call, tool_result},
};

/// How long a small file gets to load, which takes a moment in fact.
const LOAD_LIMIT: Duration = Duration::from_secs(30);

/// A session with a `rustide-cli` in a process of its own.
struct Session {
    /// The process.
    process: Child,
    /// Where the agent writes.
    input: ChildStdin,
    /// Where Rustide answers.
    output: BufReader<ChildStdout>,
}

impl Session {
    /// Starts Rustide with its configuration, in which MCP is on, and what belongs to this computer in folders inside `folder`, which the agent may use, and
    /// with the further `arguments`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started or does not answer.
    fn start(folder: &Path, arguments: &[&OsStr]) -> io::Result<Self> {
        Self::start_with(folder, &json!({ "mcp.enabled": true }), arguments)
    }

    /// Does what [`Session::start`] does with `settings` as all that the user has chosen.
    ///
    /// # Errors
    ///
    /// Returns what [`Session::start`] returns.
    fn start_with(folder: &Path, settings: &Value, arguments: &[&OsStr]) -> io::Result<Self> {
        write_settings(&folder.join("configuration"), settings)?;
        let mut command = rustide_cli();
        command.args(["mcp", "--allow"]).arg(folder).args(arguments);
        command.env("XDG_CONFIG_HOME", folder.join("configuration")).env("XDG_STATE_HOME", folder.join("state"));
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else { return Err(io::Error::other("the streams are piped")) };
        let mut session = Self { process, input, output: BufReader::new(output) };
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        session.request(&json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": client }))?;
        Ok(session)
    }

    /// Sends `message` and returns the response.
    ///
    /// # Errors
    ///
    /// Returns that Rustide ended or wrote something else than a response.
    fn request(&mut self, message: &Value) -> io::Result<Value> {
        writeln!(self.input, "{message}")?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        serde_json::from_str(&line).map_err(io::Error::other)
    }

    /// Opens `file` and types something into it, once it was read.
    ///
    /// # Errors
    ///
    /// Returns what [`Session::request`] returns, or that the file cannot be changed.
    fn change(&mut self, file: &Path) -> io::Result<()> {
        self.request(&tool_call(1, "command_file_open-file", &json!({ "path": file })))?;
        let deadline = Instant::now() + LOAD_LIMIT;
        while Instant::now() < deadline {
            let response = self.request(&tool_call(2, "command_editor_insert-text", &json!({ "text": "new " })))?;
            if !tool_result(Some(&response)).1 {
                return Ok(());
            }
        }
        Err(io::Error::other("the document takes no text"))
    }
}

/// Covers EXITING-021: unsaved changes are not written, and the error output names the documents that had some, and no others.
#[test]
fn rustide_cli_when_its_input_ends_with_unsaved_changes_should_name_the_documents_on_its_error_output() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let files = ["changed.txt", "saved.txt"].map(|name| folder.path().join(name));
    for file in &files {
        fs::write(file, "one\n").expect("the file can be written");
    }
    let [changed, saved] = &files;
    let mut session = Session::start(folder.path(), &[]).expect("the program starts");
    session.change(saved).expect("the file opens");
    session.request(&tool_call(3, "command_file_save", &json!({}))).expect("the program answers");
    session.change(changed).expect("the file opens");
    let Session { process, input, output } = session;

    // Act
    drop((input, output));
    let ended = process.wait_with_output().expect("the program ends");

    // Assert
    let errors = String::from_utf8_lossy(&ended.stderr);
    assert!(ended.status.success(), "{:?}", ended.status);
    assert_eq!(files.each_ref().map(|file| errors.contains(&file.display().to_string())), [true, false], "errors: {errors}");
    assert_eq!(fs::read_to_string(changed).ok().as_deref(), Some("one\n"), "what is unsaved is not written");
    assert_eq!(fs::read_to_string(saved).ok().as_deref(), Some("new one\n"), "what was asked to be written is");
}

/// Covers EXITING-021 with BUILDCONFIG-052: a changed solution file is not written either, and the error output names it. The agent may open solutions, since
/// the new configuration becomes the active one (BUILDCONFIG-062).
#[test]
fn rustide_cli_when_its_input_ends_with_a_changed_solution_file_should_name_it_on_its_error_output() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = folder.path().join("Shop.slnx");
    fs::write(&solution, "<Solution />").expect("the file can be written");
    let settings = json!({ "mcp.enabled": true, "mcp.allow-open-solutions": true });
    let mut session = Session::start_with(folder.path(), &settings, &[OsStr::new("--solution"), solution.as_os_str()]).expect("the program starts");
    let create = tool_call(1, "command_build_create-configuration", &json!({ "name": "Staging", "createInProjects": "false" }));
    let deadline = Instant::now() + LOAD_LIMIT;
    let mut response = session.request(&create).expect("the program answers");
    while tool_result(Some(&response)).1 && Instant::now() < deadline {
        response = session.request(&create).expect("the program answers");
    }
    let Session { process, input, output } = session;

    // Act
    drop((input, output));
    let ended = process.wait_with_output().expect("the program ends");

    // Assert
    let errors = String::from_utf8_lossy(&ended.stderr);
    assert!(!tool_result(Some(&response)).1, "{response}");
    assert!(ended.status.success(), "{:?}", ended.status);
    assert!(errors.contains(&solution.display().to_string()), "errors: {errors}");
    assert_eq!(fs::read_to_string(&solution).ok().as_deref(), Some("<Solution />"), "what is unsaved is not written");
}

/// Covers DOCK-053: a Rustide without a window neither reads nor writes the layout of the user's windows, whatever its agent does.
#[test]
fn rustide_cli_when_its_agent_moves_a_tool_window_should_leave_the_layout_of_the_user_alone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let layout_file = folder.path().join("configuration").join(RUSTIDE_FOLDER).join("window-layout.json");
    let mut session = Session::start(folder.path(), &[]).expect("the program starts");
    let text = r#"{ "format": 1, "toolWindows": { "docked": { "kind": "documents" } } }"#;
    fs::write(&layout_file, text).expect("the file can be written");
    let move_explorer = json!({ "toolWindow": "solution-explorer", "target": "edge:left" });
    let moved = session.request(&tool_call(1, "command_window_dock-tool-window", &move_explorer)).expect("the program answers");
    let Session { process, input, output } = session;

    // Act
    drop((input, output));
    let ended = process.wait_with_output().expect("the program ends");

    // Assert
    assert!(!tool_result(Some(&moved)).1, "{moved}");
    assert!(ended.status.success(), "{:?}", ended.status);
    assert_eq!(fs::read_to_string(&layout_file).ok().as_deref(), Some(text));
}

/// Covers SOLSTATE-006 and ADR 0007, point 5, for the program itself: it remembers things with the key in its folder for this computer, and both that folder
/// and the one beside the solution are closed to the agent, although it was given the folder around them.
#[test]
fn rustide_cli_when_its_agent_opens_what_rustide_keeps_for_itself_should_refuse() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution = folder.path().join("Shop.slnx");
    fs::write(&solution, "<Solution />").expect("the file can be written");
    let name = if cfg!(any(windows, target_os = "macos")) { "Rustide" } else { "rustide" };
    let closed = [folder.path().join("state").join(name).join("solution-folder.key"), folder.path().join(".rt").join("Shop.slnx").join("documents.json")];
    let open = folder.path().join("notes.txt");
    for file in closed.iter().chain([&open]) {
        fs::create_dir_all(file.parent().expect("the file is in a folder")).expect("the folder can be created");
        fs::write(file, "text").expect("the file can be written");
    }
    let mut session = Session::start(folder.path(), &[OsStr::new("--solution"), solution.as_os_str()]).expect("the program starts");

    for (file, is_refused) in closed.iter().map(|file| (file, true)).chain([(&open, false)]) {
        // Act
        let response = session.request(&tool_call(1, "command_file_open-file", &json!({ "path": file }))).expect("the program answers");

        // Assert
        let answer = response.to_string();
        assert_eq!(tool_result(Some(&response)).1, is_refused, "{}: {answer}", file.display());
        assert!(!is_refused || answer.contains("AI agents cannot change Rustide's own settings files."), "{}: {answer}", file.display());
    }
}
