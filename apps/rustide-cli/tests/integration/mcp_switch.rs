//! Behavior tests of the switch for MCP in the command-line program (MCPOPTIONS-011, MCPOPTIONS-012, MCPOPTIONS-044): it is no second door. They run the real
//! `rustide-cli` with settings of its own, because only a process that ends shows what its agent gets.

use std::{
    fs,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use gpui::TestAppContext;
use rustide_automation::AutomationEndpoint;
use rustide_user_interface::{SettingsRegistry, fixtures::expect_other_threads};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{tool_call, tool_result},
};

/// What the program says while MCP is off.
const SWITCHED_OFF: &str = "MCP is switched off. Only the user can switch it on, in Tools > Options > MCP.";

/// The longest time that the program gets to end or to answer, which takes a moment in fact.
const PATIENCE: Duration = Duration::from_secs(60);

/// The pause between two looks at a process.
const PAUSE: Duration = Duration::from_millis(20);

/// The name of the file in which a desktop Rustide publishes how it is reached.
const ENDPOINT_FILE: &str = "rustide-automation-endpoint.json";

/// The folder of Rustide in the folder that `XDG_CONFIG_HOME` names (ADR 0004).
pub(crate) const RUSTIDE_FOLDER: &str = if cfg!(any(windows, target_os = "macos")) { "Rustide" } else { "rustide" };

/// Writes `settings` as the settings of a Rustide whose `XDG_CONFIG_HOME` is `configuration`.
///
/// # Errors
///
/// Returns why they could not be written.
pub(crate) fn write_settings(configuration: &Path, settings: &Value) -> io::Result<()> {
    let folder = configuration.join(RUSTIDE_FOLDER);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("settings.json"), settings.to_string())
}

/// Returns an application whose settings have been read and switch MCP on, and the folder that holds them.
///
/// # Errors
///
/// Returns why the settings could not be written.
pub(crate) fn context_with_mcp_on() -> io::Result<(TestAppContext, TempDir)> {
    let folder = tempfile::tempdir()?;
    write_settings(folder.path(), &json!({ "mcp.enabled": true }))?;
    let context = TestAppContext::single();
    expect_other_threads(&context);
    context.update(|app| SettingsRegistry::start(app, Some(folder.path().join(RUSTIDE_FOLDER))));
    context.run_until_parked();
    Ok((context, folder))
}

/// The program in a process of its own, as an agent starts it. It is stopped when this is dropped.
pub(crate) struct Program {
    /// The process.
    process: Child,
    /// Where the agent writes.
    input: ChildStdin,
    /// Where the program answers.
    output: BufReader<ChildStdout>,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _stopped = self.process.kill();
        let _ended = self.process.wait();
    }
}

impl Program {
    /// Starts `rustide-cli mcp` with `arguments`. Its configuration and what a desktop Rustide publishes are in `folder`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    pub(crate) fn start(folder: &Path, arguments: &[&str]) -> io::Result<Self> {
        let mut command = rustide_cli();
        command.arg("mcp").args(arguments).env("XDG_CONFIG_HOME", folder).env("XDG_STATE_HOME", folder).env("XDG_RUNTIME_DIR", folder);
        command.env("RUSTIDE_DOTNET", "this-program-does-not-exist-anywhere");
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else { return Err(io::Error::other("the streams are piped")) };
        Ok(Self { process, input, output: BufReader::new(output) })
    }

    /// Sends `message` and returns the response, or an error when the program has ended.
    ///
    /// # Errors
    ///
    /// Returns that the program ended or wrote something else than a response.
    pub(crate) fn request(&mut self, message: &Value) -> io::Result<Value> {
        writeln!(self.input, "{message}")?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        serde_json::from_str(&line).map_err(io::Error::other)
    }

    /// Says hello as an agent does.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::request`] returns.
    pub(crate) fn initialize(&mut self) -> io::Result<Value> {
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        self.request(&json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": client }))
    }

    /// Waits until the program ends by itself, while the agent still holds its input, and returns how it ended and what it wrote to its output and its error
    /// output. Returns nothing when it does not end.
    fn end(&mut self) -> Option<(ExitStatus, String, String)> {
        let mut waited = Duration::ZERO;
        let status = loop {
            if let Some(status) = self.process.try_wait().ok()? {
                break status;
            }
            if waited >= PATIENCE {
                return None;
            }
            thread::park_timeout(PAUSE);
            waited += PAUSE;
        };
        let (mut output, mut errors) = (String::new(), String::new());
        self.output.read_to_string(&mut output).ok()?;
        self.process.stderr.take()?.read_to_string(&mut errors).ok()?;
        Some((status, output, errors))
    }
}

/// Covers MCPOPTIONS-011, MCPOPTIONS-046 and the exit code of MCPOPTIONS-059: until the settings say exactly that MCP is on, the program ends at once and says
/// why, attached and headless, and answers nothing. Attached, it does not even connect to the Rustide that is published.
#[test]
fn rustide_cli_when_mcp_is_off_should_end_at_once_and_say_who_can_switch_it_on() {
    let off = json!({ "mcp.enabled": false, "mcp.allow-run-and-profile-programs": true });
    let settings = [None, Some(off), Some(json!({ "mcp.enabled": "true" })), Some(json!([{ "mcp.enabled": true }]))];
    for written in settings {
        for arguments in [&[][..], &["--attach"][..]] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            if let Some(values) = &written {
                write_settings(folder.path(), values).expect("the settings can be written");
            }
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port can be opened");
            listener.set_nonblocking(true).expect("the port can be asked without waiting");
            let port = listener.local_addr().expect("the port is known").port();
            AutomationEndpoint::new(port).write(&folder.path().join(ENDPOINT_FILE)).expect("the endpoint can be written");
            let case = format!("{written:?}, {arguments:?}");

            // Act
            let mut program = Program::start(folder.path(), arguments).expect("the program starts");
            let ended = program.end();

            // Assert
            let (status, output, errors) = ended.unwrap_or_else(|| panic!("{case}: the program goes on"));
            assert!(errors.contains(SWITCHED_OFF), "{case}: {errors}");
            assert!(!status.success() && output.is_empty(), "{case}: {status:?}, {output}");
            assert!(listener.accept().is_err(), "{case}: it has connected to the published Rustide");
        }
    }
}

/// Covers MCPOPTIONS-011: with MCP on the program works, and an attached one that finds no Rustide blames no switch.
#[test]
fn rustide_cli_when_mcp_is_on_should_answer_its_agent() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_settings(folder.path(), &json!({ "mcp.enabled": true })).expect("the settings can be written");

    // Act
    let mut headless = Program::start(folder.path(), &[]).expect("the program starts");
    let answer = headless.initialize();
    let permissions = headless.request(&tool_call(1, "state_mcp_permissions", &json!({})));
    let connections = headless.request(&tool_call(2, "state_mcp_connections", &json!({})));
    let mut attached = Program::start(folder.path(), &["--attach"]).expect("the program starts");
    let (status, _, errors) = attached.end().expect("there is no Rustide to attach to");

    // Assert
    assert!(answer.is_ok_and(|response| response.get("result").is_some()));
    let (listed, is_error) = tool_result(permissions.ok().as_ref());
    let is_off = |permission: &Value| permission.get("isOn") == Some(&json!(false));
    assert!(!is_error && listed.as_array().is_some_and(|all| !all.is_empty() && all.iter().all(is_off)), "{listed}");
    assert_eq!(tool_result(connections.ok().as_ref()).0.get("count"), Some(&json!(1)), "the agent of the session is connected");
    assert!(!status.success() && !errors.trim().is_empty() && !errors.contains(SWITCHED_OFF), "{status:?}, {errors}");
}

/// Covers MCPOPTIONS-055: without a window a dangerous command is refused with the same words, and runs once the settings allow it.
#[test]
fn rustide_cli_when_a_permission_is_on_should_run_what_it_covers() {
    const REFUSAL: &str = "This did not run. It needs the permission Open Solutions, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions.";
    for is_allowed in [false, true] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        write_settings(folder.path(), &json!({ "mcp.enabled": true, "mcp.allow-open-solutions": is_allowed })).expect("the settings can be written");
        let work = tempfile::tempdir().expect("a temporary folder can be created");
        let solution = work.path().join("Shop.slnx");
        fs::write(&solution, "<Solution />").expect("the solution can be written");
        let mut program = Program::start(folder.path(), &["--allow", &work.path().to_string_lossy()]).expect("the program starts");
        program.initialize().expect("the program answers");

        // Act
        let opened = program.request(&tool_call(1, "command_file_open-project-solution", &json!({ "path": solution })));

        // Assert
        let (outcome, is_error) = tool_result(opened.ok().as_ref());
        assert_eq!(is_error, !is_allowed, "{outcome}");
        assert_eq!(outcome.get("message") == Some(&json!(REFUSAL)), !is_allowed, "{outcome}");
    }
}

/// Covers MCPOPTIONS-012 and MCPOPTIONS-044: a session that is running ends when MCP is switched off in another Rustide, although its agent does nothing.
#[test]
fn rustide_cli_when_mcp_is_switched_off_elsewhere_should_end_the_session() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_settings(folder.path(), &json!({ "mcp.enabled": true })).expect("the settings can be written");
    let mut program = Program::start(folder.path(), &[]).expect("the program starts");
    let answer = program.initialize();
    let is_running = program.process.try_wait().is_ok_and(|status| status.is_none());

    // Act
    write_settings(folder.path(), &json!({ "mcp.enabled": false })).expect("the settings can be written");
    let ended = program.end();

    // Assert
    assert!(answer.is_ok() && is_running);
    assert!(ended.is_some(), "the session goes on");
}

/// Covers MCPOPTIONS-044 for a session without a window: a permission that another Rustide switches off counts at the next command.
#[test]
fn rustide_cli_when_a_permission_is_switched_off_elsewhere_should_refuse_the_next_command() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_settings(folder.path(), &json!({ "mcp.enabled": true, "mcp.allow-exit-rustide": true })).expect("the settings can be written");
    let mut program = Program::start(folder.path(), &[]).expect("the program starts");
    program.initialize().expect("the program answers");

    // Act
    write_settings(folder.path(), &json!({ "mcp.enabled": true, "mcp.allow-exit-rustide": false })).expect("the settings can be written");
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        let refused = program.request(&tool_call(1, "command_file_exit", &json!({})));
        let still_there = program.request(&tool_call(2, "state_mcp_connections", &json!({})));
        let _sent = sender.send((refused, still_there));
    });
    let answers = receiver.recv_timeout(PATIENCE);

    // Assert
    let (refused, still_there) = answers.expect("the program answers");
    let _joined = worker.join();
    let (outcome, is_error) = tool_result(refused.ok().as_ref());
    assert!(is_error && outcome.to_string().contains("Exit Rustide"), "{outcome}");
    assert!(still_there.is_ok(), "Rustide has not exited");
}
