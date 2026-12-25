//! Behavior tests of the copies of unsaved work with the real `rustide-cli`, which is ended while somebody types, as a crash does (RECOVER-007, RECOVER-020).

use std::{
    error::Error,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rustide_workspace::RecoveryStore;
use serde_json::{Value, json};

use crate::{
    mcp_switch::{RUSTIDE_FOLDER, write_settings},
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::tool_call,
};

/// The message that begins a session.
const INITIALIZE: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;

/// The longest time that the program gets to answer or to write a copy. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(120);

/// The pause between two looks at the folder of the copies.
const PAUSE: Duration = Duration::from_millis(50);

/// A headless Rustide in a process of its own, with folders of its own. It is stopped at once when this is dropped, which is the crash.
struct RunningProgram {
    /// The process.
    process: Child,
    /// Where the agent writes, until it ends its input.
    input: Option<ChildStdin>,
    /// The answers, as another thread reads them.
    answers: mpsc::Receiver<Value>,
    /// The number of the next request.
    next_id: u32,
}

impl Drop for RunningProgram {
    fn drop(&mut self) {
        let _stopped = self.process.kill();
        let _ended = self.process.wait();
    }
}

impl RunningProgram {
    /// Starts the program with `arguments` and with its folders in `home`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    fn start(home: &Path, arguments: &[&str]) -> Result<Self, Box<dyn Error>> {
        write_settings(home, &json!({ "mcp.enabled": true }))?;
        let mut command = rustide_cli();
        command.arg("mcp").arg("--allow").arg(home).args(arguments);
        command.env("XDG_CONFIG_HOME", home).env("XDG_STATE_HOME", home).env("XDG_RUNTIME_DIR", home);
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let input = process.stdin.take().ok_or("the program has no input")?;
        let output: ChildStdout = process.stdout.take().ok_or("the program has no output")?;
        let (sender, answers) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(serde_json::from_str(&line).unwrap_or_default()).is_err() {
                    return;
                }
            }
        });
        let mut program = Self { process, input: Some(input), answers, next_id: 2 };
        program.send(INITIALIZE)?;
        program.answers.recv_timeout(PATIENCE)?;
        Ok(program)
    }

    /// Calls the tool `name` with `arguments` and returns the answer.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, Box<dyn Error>> {
        self.send(&tool_call(self.next_id, name, arguments).to_string())?;
        self.next_id += 1;
        Ok(self.answers.recv_timeout(PATIENCE)?)
    }

    /// Writes `message` to the program.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be written.
    fn send(&mut self, message: &str) -> Result<(), Box<dyn Error>> {
        writeln!(self.input.as_mut().ok_or("the input has ended")?, "{message}")?;
        Ok(())
    }

    /// Ends the input, as an agent does that goes away, and waits until the program has ended by itself.
    ///
    /// # Errors
    ///
    /// Returns that it goes on running.
    fn end_input(mut self) -> Result<(), Box<dyn Error>> {
        self.input = None;
        let deadline = Instant::now() + PATIENCE;
        while self.process.try_wait()?.is_none() {
            if Instant::now() > deadline {
                return Err("the program goes on without an agent".into());
            }
            thread::park_timeout(PAUSE);
        }
        Ok(())
    }

    /// Opens the file at `path` and types `text` in front of what it holds.
    ///
    /// # Errors
    ///
    /// Returns the answer that says why that did not work.
    fn type_into(&mut self, path: &Path, text: &str) -> Result<(), Box<dyn Error>> {
        self.call("command_file_open-file", &json!({ "path": path }))?;
        let deadline = Instant::now() + PATIENCE;
        loop {
            // The file is read in the background.
            let answer = self.call("command_editor_insert-text", &json!({ "text": text }))?;
            if answer.pointer("/result/isError") == Some(&json!(false)) {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(answer.to_string().into());
            }
            thread::park_timeout(PAUSE);
        }
    }
}

impl RunningProgram {
    /// Saves the active document and waits until nothing is unsaved.
    ///
    /// # Errors
    ///
    /// Returns what the documents are like when that does not happen.
    fn save(&mut self) -> Result<(), Box<dyn Error>> {
        self.call("command_file_save", &json!({}))?;
        let deadline = Instant::now() + PATIENCE;
        loop {
            // The file is written in the background.
            let documents = self.call("state_shell_documents", &json!({}))?.to_string().replace(['\\', ' '], "");
            if documents.contains("\"isDirty\":false") && !documents.contains("\"isDirty\":true") {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(documents.into());
            }
            thread::park_timeout(PAUSE);
        }
    }
}

/// Returns the texts of the copies that are left in `store`.
fn left_texts(store: &RecoveryStore) -> Vec<String> {
    let Ok(left) = store.find_left() else { return Vec::new() };
    left.copies().iter().filter_map(|copy| left.text(copy.id()).ok()).collect()
}

/// Returns whether there is a whole copy below `folder` whose file holds `text`, while the program that wrote it still runs.
fn is_copied(folder: &Path, text: &str) -> bool {
    let entries = |parent: &Path| fs::read_dir(parent).map_or_else(|_| Vec::new(), |found| found.filter_map(|entry| Some(entry.ok()?.path())).collect());
    let files: Vec<_> = entries(folder).iter().flat_map(|inner: &PathBuf| entries(inner)).collect();
    files.iter().any(|file| fs::read(file).is_ok_and(|bytes| bytes.windows(text.len()).any(|part| part == text.as_bytes())))
}

/// Covers RECOVER-007 and RECOVER-020: a program that is ended while somebody types leaves its copy behind, and the next one that looks finds it, because the
/// one that is gone does not hold it any more. The file is as it was.
#[test]
fn rustide_cli_when_it_is_ended_in_the_middle_of_typing_should_leave_the_copy_behind() {
    // Arrange
    let home = tempfile::tempdir().expect("a temporary folder can be created");
    let file = home.path().join("notes.txt");
    fs::write(&file, "one\n").expect("the file can be written");
    let store = RecoveryStore::new(&home.path().join(RUSTIDE_FOLDER));
    let mut program = RunningProgram::start(home.path(), &["--keep-unsaved-work"]).expect("the program can be started");
    program.type_into(&file, "typed ").expect("the program takes text");
    let deadline = Instant::now() + PATIENCE;
    while !is_copied(store.folder(), "typed one") && Instant::now() < deadline {
        thread::park_timeout(PAUSE);
    }
    let while_it_runs = left_texts(&store);

    // Act
    program.type_into(&file, "more ").expect("the program takes text");
    drop(program);

    // Assert
    assert_eq!(while_it_runs, Vec::<String>::new(), "the copies of a program that runs are not offered");
    let after = left_texts(&store);
    assert!(matches!(after.as_slice(), [text] if text.contains("typed ") && text.ends_with("one\n")), "left: {after:?}");
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("one\n"));
}

/// Covers RECOVER-007: without the flag a Rustide without a window writes no copies, and it leaves those of others alone.
#[test]
fn rustide_cli_when_the_flag_is_missing_should_write_no_copies() {
    // Arrange
    let home = tempfile::tempdir().expect("a temporary folder can be created");
    let file = home.path().join("notes.txt");
    fs::write(&file, "one\n").expect("the file can be written");
    let store = RecoveryStore::new(&home.path().join(RUSTIDE_FOLDER));
    let mut program = RunningProgram::start(home.path(), &[]).expect("the program can be started");

    // Act
    program.type_into(&file, "typed ").expect("the program takes text");
    let unsaved_work = program.call("state_files_unsaved-work", &json!({})).expect("the state can be read");

    // Assert
    assert!(unsaved_work.to_string().contains("isOpen"), "state: {unsaved_work}");
    assert!(!store.folder().exists(), "the folder of the copies is not even made");
}

/// Covers RECOVER-006, RECOVER-007 and EXITING-021: when the agent goes away, nobody was asked about what is unsaved, so its newest text is kept for the next
/// start. What was saved leaves nothing behind, and neither does a session with nothing unsaved.
#[test]
fn rustide_cli_when_the_input_ends_should_keep_only_what_is_unsaved() {
    for is_other_unsaved in [true, false] {
        // Arrange
        let home = tempfile::tempdir().expect("a temporary folder can be created");
        let [saved, other] = ["saved.txt", "other.txt"].map(|name| home.path().join(name));
        for file in [&saved, &other] {
            fs::write(file, "one\n").expect("the file can be written");
        }
        let store = RecoveryStore::new(&home.path().join(RUSTIDE_FOLDER));
        let mut program = RunningProgram::start(home.path(), &["--keep-unsaved-work"]).expect("the program can be started");
        program.type_into(&saved, "typed ").expect("the program takes text");
        program.save().expect("the file can be saved");
        if is_other_unsaved {
            program.type_into(&other, "newest ").expect("the program takes text");
        }

        // Act
        program.end_input().expect("the program ends");

        // Assert
        let expected = if is_other_unsaved { vec!["newest one\n".to_owned()] } else { Vec::new() };
        assert_eq!(left_texts(&store), expected, "is something unsaved: {is_other_unsaved}");
        assert_eq!(fs::read_to_string(&other).ok().as_deref(), Some("one\n"), "nobody asked for that to be written");
    }
}
