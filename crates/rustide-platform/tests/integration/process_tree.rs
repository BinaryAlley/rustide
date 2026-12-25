//! Integration tests for [`ProcessTree`].
//!
//! The programs they start are shells whose innermost program writes back what it reads, once its input ends. All programs of a tree share the input and
//! output, so the output ends only when the last of them has ended, and a line that comes back proves that the innermost one was still alive. No test waits for
//! time to pass.

use std::{
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    process::{ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::Arc,
    thread,
};

use rustide_platform::ProcessTree;

/// How the outer shell runs the inner one.
#[derive(Debug, Clone, Copy)]
enum Outer {
    /// It waits until the inner one has ended, as Git waits for a hook.
    Waits,
    /// It ends at once and leaves the inner one behind, as Git does with its maintenance in the background.
    Leaves,
}

/// Returns a shell that starts another shell, which writes "ready" and then starts a program that writes back its input.
#[cfg(windows)]
fn nested_shells(outer: Outer) -> Command {
    use std::os::windows::process::CommandExt as _;

    let start = match outer {
        Outer::Waits => "",
        Outer::Leaves => "start /b ",
    };
    let mut command = Command::new("cmd");
    command.raw_arg(format!(r#"/d /s /c "{start}cmd /d /s /c "echo ready&findstr ."""#));
    command
}

/// Returns a shell that starts another shell, which writes "ready" and then starts a program that writes back its input.
#[cfg(not(windows))]
fn nested_shells(outer: Outer) -> Command {
    let wait = match outer {
        Outer::Waits => "wait",
        Outer::Leaves => "",
    };
    let mut command = Command::new("sh");
    // A shell gives a program in the background an empty input, so the real one is handed over as number 3.
    command.arg("-c").arg(format!("exec 3<&0\nsh -c 'echo ready; cat <&3; exit' &\n{wait}"));
    command
}

/// A running tree, and its input and output.
struct RunningTree {
    /// The tree.
    tree: ProcessTree,
    /// The input that all its programs share.
    input: ChildStdin,
    /// The output that all its programs share.
    output: BufReader<ChildStdout>,
}

impl RunningTree {
    /// Starts [`nested_shells`] and waits until the inner one runs.
    ///
    /// # Errors
    ///
    /// Returns why the shells could not be started, or what they wrote instead.
    fn start(outer: Outer) -> Result<Self, String> {
        let mut command = nested_shells(outer);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (tree, streams) = ProcessTree::spawn(&mut command).map_err(|error| error.to_string())?;
        let input = streams.stdin.ok_or("there is no input")?;
        let mut output = BufReader::new(streams.stdout.ok_or("there is no output")?);
        let mut line = String::new();
        output.read_line(&mut line).map_err(|error| error.to_string())?;
        if line.trim() == "ready" { Ok(Self { tree, input, output }) } else { Err(format!("the shells wrote {line:?}")) }
    }
}

/// Writes a line for whatever is left of the tree that reads `input`, closes the input, and returns what still comes out of `output` until all programs of the
/// tree have ended.
fn last_words(mut input: ChildStdin, mut output: BufReader<ChildStdout>) -> String {
    let _is_anyone_reading = input.write_all(b"still alive\n");
    drop(input);
    let mut rest = String::new();
    let _length = output.read_to_string(&mut rest);
    rest
}

/// Covers GITBASE-032: cancelling reaches what the program started, such as a hook of Git. It is repeated because the programs start each other while the tree
/// is being set up.
#[test]
fn end_when_the_program_started_others_should_end_all_of_them() {
    for attempt in 0..20 {
        // Arrange
        let RunningTree { tree, input, output } = RunningTree::start(Outer::Waits).expect("the shells run");

        // Act
        let ended = tree.end();

        // Assert
        let status = tree.wait();
        assert!(ended.is_ok(), "attempt {attempt}: {ended:?}");
        assert!(status.as_ref().is_ok_and(|status| !status.success()), "attempt {attempt}: {status:?}");
        assert_eq!(last_words(input, output), "", "attempt {attempt}");
    }
}

#[test]
fn wait_when_the_tree_is_left_alone_should_return_how_the_program_ended() {
    // Arrange
    let RunningTree { tree, input, output } = RunningTree::start(Outer::Waits).expect("the shells run");

    // Act
    let rest = last_words(input, output);
    let statuses = [tree.wait(), tree.wait()];

    // Assert
    assert_eq!(rest.trim(), "still alive");
    assert!(statuses.iter().all(|status| status.as_ref().is_ok_and(ExitStatus::success)), "{statuses:?}");
}

/// Covers GITBASE-032: one thread waits for the program while the user cancels it from another.
#[test]
fn end_when_another_thread_waits_should_let_it_return() {
    // Arrange
    let RunningTree { tree, input, output } = RunningTree::start(Outer::Waits).expect("the shells run");
    let tree = Arc::new(tree);
    let waiting_tree = Arc::clone(&tree);
    let waiter = thread::spawn(move || waiting_tree.wait());

    // Act
    let ended = tree.end();

    // Assert
    let status = waiter.join().expect("the thread does not panic");
    assert!(ended.is_ok(), "{ended:?}");
    assert!(status.as_ref().is_ok_and(|status| !status.success()), "{status:?}");
    assert_eq!(last_words(input, output), "");
}

/// What a program leaves behind on purpose when it ends well is not Rustide's to stop.
#[test]
fn end_when_the_program_has_ended_should_leave_what_it_left_behind() {
    // Arrange
    let RunningTree { tree, input, output } = RunningTree::start(Outer::Leaves).expect("the shells run");
    let status = tree.wait();

    // Act
    let ended = [tree.end(), tree.end()];

    // Assert
    assert!(status.as_ref().is_ok_and(ExitStatus::success), "{status:?}");
    assert!(ended.iter().all(Result::is_ok), "{ended:?}");
    assert_eq!(last_words(input, output).trim(), "still alive");
}

/// Covers GITBASE-033: Rustide that closes while Git still writes does not cut it off. Whoever wants the programs to end says so.
#[test]
fn drop_when_the_program_still_runs_should_let_it_finish() {
    // Arrange
    let RunningTree { tree, input, output } = RunningTree::start(Outer::Waits).expect("the shells run");

    // Act
    drop(tree);

    // Assert
    assert_eq!(last_words(input, output).trim(), "still alive");
}

#[test]
fn end_when_another_tree_runs_should_leave_it_alone() {
    // Arrange
    let ended = RunningTree::start(Outer::Waits).expect("the shells run");
    let other = RunningTree::start(Outer::Waits).expect("the shells run");

    // Act
    let result = ended.tree.end();

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(last_words(other.input, other.output).trim(), "still alive");
}

/// Covers MEMPROF-011: the Memory Profiler leaves out the programs that Rustide runs in the background, which are those of its trees.
#[test]
fn running_ids_when_a_tree_is_there_should_have_its_program_until_the_tree_is_dropped() {
    // Arrange
    let RunningTree { tree, input, output } = RunningTree::start(Outer::Waits).expect("the shells run");

    // Act
    let id = tree.id();
    let during = ProcessTree::running_ids();
    let ended = tree.end_by_force();
    let status = tree.wait();
    drop(tree);
    let after = ProcessTree::running_ids();

    // Assert
    assert!(ended.is_ok() && status.is_ok(), "{ended:?}, {status:?}");
    assert_eq!((during.contains(&id), after.contains(&id)), (true, false));
    drop((input, output));
}

#[test]
fn spawn_when_there_is_no_such_program_should_fail() {
    // Arrange
    let mut command = Command::new("this-program-does-not-exist-anywhere");

    // Act
    let result = ProcessTree::spawn(&mut command);

    // Assert
    assert!(result.is_err_and(|error| error.kind() == io::ErrorKind::NotFound));
}

/// Covers BUILDBASE-026: what a build started is ended also when the program in between is gone already.
#[test]
fn end_by_force_when_called_should_end_everything_that_is_left() {
    for (case, outer) in [("the program waits", Outer::Waits), ("the program has left another one behind", Outer::Leaves)] {
        // Arrange
        let RunningTree { tree, input, output } = RunningTree::start(outer).expect("the shells run");

        // Act
        let ended = [tree.end_by_force(), tree.end_by_force()];

        // Assert
        assert!(ended.iter().all(Result::is_ok), "case: {case}: {ended:?}");
        assert_eq!(last_words(input, output), "", "case: {case}");
        let status = tree.wait();
        assert!(status.is_ok() && tree.end_by_force().is_ok(), "case: {case}: {status:?}");
    }
}
