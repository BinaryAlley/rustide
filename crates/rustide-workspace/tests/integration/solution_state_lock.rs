//! Integration tests for [`SolutionStateLock`] (ADR 0007, point 14): who looks at what is remembered and changes it does both without anybody in between. What
//! others put in its way is in `hostile_input.rs`. Every folder, the one of the key included, is a temporary one.

use std::{
    env, fs,
    io::{self, BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use rustide_platform::is_hidden_folder;
use rustide_workspace::{SolutionStateError, SolutionStateFolder, SolutionStateLock, StateFileName, fixtures::SolutionOnDisk};

/// Only a guard against a test that never ends; no test asserts how long something takes.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// The variable that tells the process of a test to take the lock of the solution it names, and to keep it until it is ended.
const HOLDER: &str = "RUSTIDE_TEST_HOLD_LOCK_OF";

/// The variable that names the folder of the key to such a process.
const HOLDER_KEY: &str = "RUSTIDE_TEST_HOLD_LOCK_KEY";

/// What such a process writes once it has the lock.
const HELD: &str = "the lock is held";

/// Returns `name` as the name of a file or folder.
fn named(name: &str) -> StateFileName {
    SolutionOnDisk::state_name(name)
}

/// Does `work` on a thread of its own and returns what it gives, or why it did not end.
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, RecvTimeoutError> {
    let (sender, ended) = mpsc::channel();
    thread::spawn(move || sender.send(work()));
    ended.recv_timeout(WAIT_LIMIT)
}

/// Adds one to the number that `state` remembers, which is wrong as soon as somebody else does that between the two steps.
///
/// # Errors
///
/// Returns why the number could not be remembered.
fn count_one_more(state: &SolutionStateFolder) -> Result<(), SolutionStateError> {
    let count = state.read(&named("count.json")).and_then(|content| String::from_utf8(content).ok()).and_then(|text| text.parse::<usize>().ok());
    state.write(&named("count.json"), (count.unwrap_or_default() + 1).to_string().as_bytes())
}

/// Threads of one process have the folder twice, once each from its own start and once as a copy.
#[test]
fn lock_when_several_look_and_change_at_once_should_let_one_after_the_other() {
    // Arrange
    const HOLDER_COUNT: usize = 6;
    const ROUND_COUNT: usize = 25;
    let files = SolutionOnDisk::new();
    let shared = files.state_folder();
    let start = Arc::new(Barrier::new(HOLDER_COUNT));

    // Act
    let folders = (0..HOLDER_COUNT).map(|index| if index % 2 == 0 { shared.clone() } else { files.state_folder() });
    let holders: Vec<_> = folders
        .map(|state| {
            let begin = Arc::clone(&start);
            thread::spawn(move || {
                begin.wait();
                for _ in 0..ROUND_COUNT {
                    let held = state.lock().expect("the folder is writable");
                    count_one_more(&state).expect("the folder is writable");
                    drop(held);
                }
            })
        })
        .collect();
    let are_done = in_time(move || holders.into_iter().all(|holder| holder.join().is_ok()));

    // Assert
    assert_eq!(are_done, Ok(true), "a lock could not be taken");
    let expected = (HOLDER_COUNT * ROUND_COUNT).to_string();
    assert_eq!(shared.read(&named("count.json")).map(|count| String::from_utf8_lossy(&count).into_owned()), Some(expected));
}

/// The functions of the folder neither take the lock nor ask for it: otherwise the holder would wait for itself, and reading would wait for others.
#[test]
fn lock_when_held_should_keep_nobody_from_using_the_files() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    let held = state.lock().expect("the folder is writable");

    for (case, user) in [("the holder", state), ("somebody else", files.state_folder())] {
        // Act
        let used = in_time(move || {
            let written = user.write(&named("builds/a.json"), b"{}");
            let renamed = user.rename(&named("builds/a.json"), &named("builds/a.void.json"));
            let read = user.read(&named("builds/a.void.json"));
            let listed = user.files_in(&named("builds")).len();
            (written, renamed, read, listed, user.remove(&named("builds/a.void.json")))
        });

        // Assert
        assert_eq!(used, Ok((Ok(()), Ok(()), Some(b"{}".to_vec()), 1, Ok(()))), "case: {case}");
    }
    drop(held);
}

#[test]
fn lock_when_another_solution_in_the_folder_holds_its_own_should_not_wait() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [first, second] = ["Shop.slnx", "Shop.sln"].map(|name| SolutionStateFolder::new(&files.solution_folder().join(name), &files.key_folder()));
    let held = first.lock().expect("the folder is writable");

    // Act
    let other = in_time(move || second.lock().is_ok());

    // Assert
    assert_eq!(other, Ok(true));
    drop(held);
}

/// Covers SOLSTATE-001 to SOLSTATE-003 when the lock is the first thing that needs the folder, and that nothing of the lock is left.
#[test]
fn lock_when_the_folder_is_new_should_make_it_as_writing_does_and_leave_no_file() {
    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();

    // Act
    let held = state.lock();

    // Assert
    assert!(held.is_ok(), "unexpected result: {:?}", held.err());
    assert!(files.path("Shop/.rt/Shop.slnx/folder.lock").is_file(), "no file holds the lock");
    drop(held);
    assert_eq!(files.everything_below("Shop").into_keys().collect::<Vec<_>>(), ["Shop/.rt", "Shop/.rt/.gitignore", "Shop/.rt/Shop.slnx"]);
    assert_eq!(fs::read_to_string(files.path("Shop/.rt/.gitignore")).map(|text| text.trim().to_owned()).ok().as_deref(), Some("*"));
    let folder = files.path("Shop/.rt");
    assert!(is_hidden_folder(&folder, &fs::metadata(&folder).expect("the folder was made")));
}

/// A file left by a crash or a power cut holds nothing.
#[test]
fn lock_when_a_file_of_it_was_left_behind_should_be_given_at_once() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/.rt/Shop.slnx/folder.lock", "");
    let state = files.state_folder();

    // Act
    let taken = in_time(move || [(), ()].map(|()| state.lock().map(drop).is_ok()));

    // Assert
    assert_eq!(taken, Ok([true, true]));
    assert!(!files.path("Shop/.rt/Shop.slnx/folder.lock").exists(), "the file is there only while the lock is held");
}

/// Holds the lock that [`HOLDER`] names until the process is ended.
///
/// # Errors
///
/// Returns why the lock was not given or nobody listens.
fn hold_until_ended(solution_path: &Path) -> io::Result<()> {
    let key_folder = env::var_os(HOLDER_KEY).ok_or_else(|| io::Error::other("the test does not name the folder of the key"))?;
    let _held: SolutionStateLock =
        SolutionStateFolder::new(solution_path, Path::new(&key_folder)).lock().map_err(|error| io::Error::other(format!("{error:?}")))?;
    writeln!(io::stdout(), "\n{HELD}")?;
    let mut never = String::new();
    io::stdin().read_line(&mut never).map(drop)
}

/// Another Rustide holds the lock and is ended by force: until then nobody else gets it, and then somebody does.
#[test]
fn lock_when_another_process_holds_it_should_wait_until_that_has_ended() {
    if let Some(solution_path) = env::var_os(HOLDER) {
        hold_until_ended(Path::new(&solution_path)).expect("the lock is free and the test listens");
        return;
    }

    // Arrange
    let files = SolutionOnDisk::new();
    let state = files.state_folder();
    let test_name = "solution_state_lock::lock_when_another_process_holds_it_should_wait_until_that_has_ended";
    let mut process = Command::new(env::current_exe().expect("the test is a program"))
        .args([test_name, "--exact", "--nocapture"])
        .env(HOLDER, files.solution_path())
        .env(HOLDER_KEY, files.key_folder())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the test can run itself");
    let output = BufReader::new(process.stdout.take().expect("the output is piped"));
    let is_held = output.lines().map_while(Result::ok).any(|line| line == HELD);
    let is_ended = Arc::new(AtomicBool::new(false));

    // Act
    let (waiting_state, seen_end) = (state.clone(), Arc::clone(&is_ended));
    let (waits, has_begun) = mpsc::channel();
    let waiter = thread::spawn(move || {
        in_time(move || {
            waits.send(()).expect("the test waits for this");
            let held = waiting_state.lock();
            (held.is_ok(), seen_end.load(Ordering::SeqCst))
        })
    });
    has_begun.recv().expect("the other thread runs");
    // Enough for a lock that does not wait to be given meanwhile.
    for _ in 0..50 {
        state.write(&named("documents.json"), b"{}").expect("the folder is writable");
    }
    is_ended.store(true, Ordering::SeqCst);
    process.kill().expect("the process runs");
    process.wait().expect("the process ends");
    let taken = waiter.join().expect("the waiting does not panic");

    // Assert
    assert!(is_held, "the other process did not get the lock");
    assert_eq!(taken, Ok((true, true)), "whether the lock was given, and only after the other process was ended");
    assert!(in_time(move || state.lock().is_ok()).unwrap_or_default(), "the lock cannot be taken again");
}
