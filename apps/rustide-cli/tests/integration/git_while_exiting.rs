//! Behavior tests of what Git does when Rustide exits (GITBASE-095, GITCHANGES-031). They run the real `rustide-cli`, because only a process that ends shows
//! what happens to the programs it started.

use std::{
    ffi::OsString,
    fs,
    io::{self, BufRead as _, BufReader, Write as _},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use rustide_git::fixtures::TestRepository;
use rustide_platform::{FolderDepth, FolderWatch};
use serde_json::{Value, json};

use crate::{
    mcp_switch::write_settings,
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{tool_call, tool_result},
};

/// A headless Rustide in a process of its own, with the solution of a repository open, as an agent starts it. It exits when this is dropped, because that
/// closes its input.
struct RustideProcess {
    /// The process.
    process: Child,
    /// Where the agent writes. Rustide exits when it closes.
    input: ChildStdin,
    /// Where Rustide answers.
    output: BufReader<ChildStdout>,
    /// The number of requests so far.
    request_count: u32,
}

impl RustideProcess {
    /// Starts Rustide, in whose settings MCP is on, with the solution `Shop.slnx` of `repository` and waits until the repository was read.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started, that it ended, or that it does not show the repository.
    fn start(repository: &TestRepository) -> io::Result<Self> {
        let mut command = rustide_cli();
        command.args([OsString::from("mcp"), OsString::from("--solution"), repository.path("Shop.slnx").into()]);
        repository.prepare(command.env("RUSTIDE_DOTNET", "this-program-does-not-exist-anywhere"));
        let configuration = command.get_envs().find(|(name, _)| *name == "XDG_CONFIG_HOME").and_then(|(_, value)| value).map(PathBuf::from);
        let own_folder = configuration.ok_or_else(|| io::Error::other("the configuration has no folder of its own"))?;
        write_settings(&own_folder, &json!({ "mcp.enabled": true }))?;
        command.env("XDG_STATE_HOME", own_folder);
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else { return Err(io::Error::other("the streams are piped")) };
        let mut rustide = Self { process, input, output: BufReader::new(output), request_count: 0 };
        rustide.request(&json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }))?;
        writeln!(rustide.input, "{}", json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        loop {
            let state = rustide.repository()?;
            match state.get("status").and_then(Value::as_str) {
                Some("ready") => return Ok(rustide),
                Some("no-solution" | "reading") => {}
                _ => return Err(io::Error::other(format!("the repository cannot be read: {state}"))),
            }
        }
    }

    /// Sends `message` and returns the response.
    ///
    /// # Errors
    ///
    /// Returns that Rustide ended or wrote something else than a response.
    fn request(&mut self, message: &Value) -> io::Result<Value> {
        writeln!(self.input, "{message}")?;
        self.input.flush()?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        serde_json::from_str(&line).map_err(io::Error::other)
    }

    /// Calls the tool `name` with `arguments` and returns its result.
    ///
    /// # Errors
    ///
    /// Returns what [`RustideProcess::request`] returns, or the result when the tool failed.
    fn call(&mut self, name: &str, arguments: &Value) -> io::Result<Value> {
        self.request_count += 1;
        let response = self.request(&tool_call(self.request_count, name, arguments))?;
        match tool_result(Some(&response)) {
            (value, false) => Ok(value),
            (_, true) => Err(io::Error::other(response.to_string())),
        }
    }

    /// Returns the state `git.repository`.
    ///
    /// # Errors
    ///
    /// Returns what [`RustideProcess::call`] returns.
    fn repository(&mut self) -> io::Result<Value> {
        self.call("state_git_repository", &json!({}))
    }

    /// Ends the agent's session, so that Rustide exits, and returns the process.
    fn close(self) -> Child {
        self.process
    }
}

/// Makes a repository with a solution and the new file `slow.txt`. Staging that file tells in the folder `signals` next to the repository that it has
/// `started`, waits there for the file `go`, and then takes another two seconds. Reading the repository does not do this.
///
/// # Errors
///
/// Returns what failed.
fn repository_with_slow_file() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    fs::create_dir_all(repository.root().join("signals"))?;
    let filter = "touch ../signals/started; count=0; while [ ! -e ../signals/go ] && [ $count -lt 600 ]; do sleep 0.1; count=$((count+1)); done; sleep 2; cat";
    repository.git(["config", "filter.slow.clean", filter])?;
    repository.write(".gitattributes", "slow.txt filter=slow\n")?;
    repository.commit_file("Shop.slnx", "<Solution />")?;
    repository.write("slow.txt", "slow\n")?;
    Ok(repository)
}

/// Has `rustide` stage the slow file, and returns once Git is at it.
///
/// # Errors
///
/// Returns why Rustide does not stage it.
fn stage_slow_file(rustide: &mut RustideProcess, repository: &TestRepository) -> io::Result<()> {
    rustide.call("command_git_stage-all", &json!({}))?;
    let started = repository.root().join("signals").join("started");
    while !started.exists() {
        let state = rustide.repository()?;
        if state.get("runningOperation").is_none_or(Value::is_null) && !started.exists() {
            return Err(io::Error::other(format!("nothing is staged: {state}")));
        }
    }
    Ok(())
}

/// Lets the filter of [`repository_with_slow_file`] go on.
///
/// # Errors
///
/// Returns why it cannot be told to.
fn let_filter_go_on(repository: &TestRepository) -> io::Result<()> {
    fs::write(repository.root().join("signals").join("go"), "")
}

/// Returns whether the slow file is staged.
///
/// # Errors
///
/// Returns what Git said when it fails.
fn is_slow_file_staged(repository: &TestRepository) -> io::Result<bool> {
    repository.git(["ls-files", "--cached", "slow.txt"]).map(|names| names == "slow.txt")
}

/// Covers GITBASE-095: Rustide ends only after the operation.
#[test]
fn rustide_cli_when_it_exits_while_git_works_should_wait_for_it() {
    // Arrange
    let repository = repository_with_slow_file().expect("git works");
    let mut rustide = RustideProcess::start(&repository).expect("Rustide starts");
    stage_slow_file(&mut rustide, &repository).expect("the file is being staged");

    // Act
    let mut exiting = rustide.close();
    let_filter_go_on(&repository).expect("the folder is writable");
    let status = exiting.wait();

    // Assert
    assert!(status.is_ok_and(|status| status.success()));
    assert!(is_slow_file_staged(&repository).expect("git works"), "Rustide was gone before Git was done");
}

/// Covers GITBASE-095: Rustide does not wait for ever, and what it leaves behind is not ended with it. This takes the ten seconds that Rustide waits.
#[test]
fn rustide_cli_when_git_takes_too_long_should_exit_and_leave_it_to_finish() {
    // Arrange
    let repository = repository_with_slow_file().expect("git works");
    let mut rustide = RustideProcess::start(&repository).expect("Rustide starts");
    stage_slow_file(&mut rustide, &repository).expect("the file is being staged");
    let (mut watch, mut events) = FolderWatch::start().expect("folders can be watched");
    watch.watch(&repository.path(".git"), FolderDepth::FolderOnly).expect("the folder can be watched");
    let (sender, changes) = mpsc::channel();
    let _watching = thread::spawn(move || while gpui::block_on(events.next()).is_some() && sender.send(()).is_ok() {});

    // Act
    let status = rustide.close().wait();

    // Assert
    let is_staged_early = is_slow_file_staged(&repository).expect("git works");
    let_filter_go_on(&repository).expect("the folder is writable");
    // Were Git gone, nothing would change any more, so waiting has an end.
    while !is_slow_file_staged(&repository).expect("git works") && changes.recv_timeout(Duration::from_secs(30)).is_ok() {}
    assert!(status.is_ok_and(|status| status.success()));
    assert!(!is_staged_early, "Git was still waiting");
    assert!(is_slow_file_staged(&repository).expect("git works"), "Git was ended together with Rustide");
}

/// Covers GITCHANGES-031: the unfinished message is in Rustide's configuration folder, also when Rustide exits right after it was typed, and not in the
/// repository.
#[test]
fn rustide_cli_when_it_exits_should_keep_the_unfinished_commit_message() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Shop.slnx", "<Solution />").expect("git works");
    let mut rustide = RustideProcess::start(&repository).expect("Rustide starts");
    rustide.call("command_git_set-commit-message", &json!({ "text": "not finished yet" })).expect("the message is taken");

    // Act
    let status = rustide.close().wait();

    // Assert
    let configuration = repository.root().join("home").join(if cfg!(any(windows, target_os = "macos")) { "Rustide" } else { "rustide" });
    let kept: Vec<String> = fs::read_dir(configuration.join("commit-messages"))
        .expect("the folder is there")
        .filter_map(|entry| fs::read(entry.ok()?.path()).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect();
    assert!(status.is_ok_and(|status| status.success()));
    assert!(kept.iter().any(|text| text.contains("not finished yet")), "kept: {kept:?}");
    assert_eq!(repository.git(["status", "--porcelain"]).ok().as_deref(), Some(""));
}
