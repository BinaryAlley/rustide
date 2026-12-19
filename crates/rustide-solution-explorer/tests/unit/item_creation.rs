//! Unit tests for [`ItemCreation`].

#[cfg(unix)]
use std::os::unix::fs::symlink;
#[cfg(windows)]
use std::process::{Command, Stdio};
use std::{
    fs, io, iter,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FileAccess, FolderPlace, GIT_FOLDER_REFUSAL, WorkInProgress};
use rustide_workspace::NewItem;

use super::{CreationEnd, ItemCreation, WantedItems, first_free_name, first_taken};

/// What an agent is told about a file in none of its folders (MCPOPTIONS-059).
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// The length of a file that takes a while to write.
const LARGE_FILE_LENGTH: usize = 32 << 20;

/// Returns the items that `text` names, each with its own name as its contents.
fn named(text: &str) -> WantedItems {
    let items = NewItem::parse_list(text, true).expect("the names are good");
    WantedItems::Named(items.into_iter().map(|item| (item.clone(), item.name().to_owned())).collect())
}

/// Returns what a person may do.
fn everything() -> FileAccess {
    TestAppContext::single().update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| FileAccess::now(user_app)))
}

/// Returns what an agent may do that was given the folder `folder`.
fn of_an_agent(folder: &Path) -> FileAccess {
    let connection = AgentConnectionId::new(1);
    TestAppContext::single().update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(folder).follow()]);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), |agent_app| FileAccess::now(agent_app))
    })
}

/// Goes on with `creation` to its end, for which a busy disk needs several turns, and returns how it ended.
fn finish(creation: &mut ItemCreation) -> CreationEnd {
    loop {
        if let Some(end) = creation.advance() {
            return end;
        }
    }
}

/// Makes `wanted` in `root`, stopping when `stop` says so, and returns how it ended and the names of what was made.
fn make(root: &Path, wanted: WantedItems, stop: &Arc<AtomicBool>) -> (CreationEnd, Vec<String>) {
    let mut creation = ItemCreation::new(root.to_path_buf(), wanted, everything(), Arc::clone(stop), WorkInProgress::default());
    let end = finish(&mut creation);
    (end, creation.made().iter().map(|item| item.name().to_owned()).collect())
}

/// Covers FILEOP-023: a folder that came with an earlier name is no name that exists.
#[test]
fn advance_when_a_folder_is_named_after_a_file_in_it_should_make_both() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let (end, made) = make(root.path(), named("Data/Order.cs, Data/, README"), &Arc::default());

    // Assert
    assert_eq!((end, made), (CreationEnd::Succeeded, ["Order.cs", "Data", "README"].map(str::to_owned).to_vec()));
    assert_eq!(fs::read_to_string(root.path().join("Data/Order.cs")).ok().as_deref(), Some("Order.cs"));
}

/// Covers FILEOP-023: each of many names in one folder is looked at before anything is made.
#[test]
fn advance_when_a_later_name_in_the_same_folder_is_taken_should_make_nothing() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("Data")).expect("the folder can be made");
    fs::write(root.path().join("Data/Third.cs"), "someone else's").expect("the file can be written");

    // Act
    let (end, made) = make(root.path(), named("Data/First.cs, New/Second.cs, Data/Third.cs"), &Arc::default());

    // Assert
    assert!(matches!(&end, CreationEnd::Failed(failure) if failure.message == "Third.cs already exists here."), "{end:?}");
    assert_eq!(made, Vec::<String>::new());
    assert!(!root.path().join("Data/First.cs").exists() && !root.path().join("New").exists());
}

/// Covers FILEOP-003: a name that gets taken after the check is not replaced, and what was made before stays.
#[test]
fn advance_when_a_name_is_taken_meanwhile_should_keep_what_is_there_and_what_was_made() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let mut creation =
        ItemCreation::new(root.path().to_path_buf(), named("First.cs, Second.cs, Third.cs"), everything(), Arc::default(), WorkInProgress::default());
    creation.checked_count = creation.waiting.len();
    fs::write(root.path().join("Second.cs"), "someone else's").expect("the file can be written");

    // Act
    let end = finish(&mut creation);

    // Assert
    assert!(matches!(&end, CreationEnd::Failed(failure) if failure.message == "Second.cs already exists here."), "{end:?}");
    assert_eq!(creation.made().len(), 1);
    assert_eq!(fs::read_to_string(root.path().join("Second.cs")).ok().as_deref(), Some("someone else's"));
    assert!(root.path().join("First.cs").is_file() && !root.path().join("Third.cs").exists());
}

/// Covers EXITING-010 and EXITING-014: what waits for a stopped operation waits until the file is complete, without the user interface thread. The file is
/// large, so that the operation is stopped while it is being written.
#[test]
fn advance_when_it_is_stopped_on_another_thread_should_be_under_way_until_the_item_is_complete() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let contents = "x".repeat(LARGE_FILE_LENGTH);
    let items = NewItem::parse_list("First/Order.cs, Second/Order.cs", true).expect("the names are good");
    let wanted = WantedItems::Named(items.into_iter().map(|item| (item, contents.clone())).collect());
    let (stop, under_way) = (Arc::new(AtomicBool::new(false)), WorkInProgress::default());
    let mut creation = ItemCreation::new(root.path().to_path_buf(), wanted, everything(), Arc::clone(&stop), under_way.clone());
    let waiting = TestAppContext::single();
    waiting.executor().allow_parking();
    let first_folder = root.path().join("First");

    thread::scope(|scope| {
        // Act
        let working = scope.spawn(move || iter::repeat_with(|| creation.advance()).find_map(|end| end));
        while !first_folder.exists() && !working.is_finished() {
            thread::yield_now();
        }
        stop.store(true, Ordering::Relaxed);
        waiting.foreground_executor().block_test(under_way.finished());
        let length = fs::metadata(first_folder.join("Order.cs")).map_or(0, |metadata| metadata.len());
        let end = working.join().expect("the thread does not panic");

        // Assert
        assert_eq!(usize::try_from(length), Ok(LARGE_FILE_LENGTH), "the file is complete when the wait is over");
        assert_eq!(end, Some(CreationEnd::Stopped));
        assert!(!root.path().join("Second").exists(), "nothing more is made");
    });
}

/// Covers FILEOP-004: nothing more is made once the user has stopped it.
#[test]
fn advance_when_it_is_stopped_should_make_nothing_more() {
    for wanted in [named("Order.cs"), WantedItems::FirstFreeFolder] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let stop = Arc::new(AtomicBool::new(false));
        stop.store(true, Ordering::Relaxed);

        // Act
        let (end, made) = make(root.path(), wanted, &stop);

        // Assert
        assert_eq!((end, made), (CreationEnd::Stopped, Vec::new()));
        assert_eq!(fs::read_dir(root.path()).expect("the folder can be read").count(), 0);
    }
}

/// Covers FILEOP-030.
#[test]
fn advance_when_a_first_folder_is_wanted_should_take_the_lowest_free_number() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("NewFolder1")).expect("the folder can be made");
    fs::write(root.path().join("NewFolder2"), "").expect("the file can be written");
    fs::create_dir_all(root.path().join("NewFolder4")).expect("the folder can be made");

    // Act
    let (end, made) = make(root.path(), WantedItems::FirstFreeFolder, &Arc::default());

    // Assert
    assert_eq!((end, made), (CreationEnd::Succeeded, vec!["NewFolder3".to_owned()]));
    assert!(root.path().join("NewFolder3").is_dir());
}

/// Covers FILEOP-212 and GITBASE-098 where only the disk is asked: an agent makes nothing of a list when one name leads into Git's folder, and a person does.
#[test]
fn advance_when_a_name_leads_into_gits_folder_should_refuse_an_agent_everything() {
    for is_refused in [true, false] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let access = if is_refused { of_an_agent(root.path()) } else { everything() };
        let mut creation = ItemCreation::new(root.path().to_path_buf(), named("Order.cs, .git/config"), access, Arc::default(), WorkInProgress::default());

        // Act
        let end = finish(&mut creation);

        // Assert
        assert_eq!(matches!(&end, CreationEnd::Failed(failure) if failure.message == GIT_FOLDER_REFUSAL), is_refused, "{end:?}");
        assert_eq!(root.path().join("Order.cs").exists(), !is_refused);
    }
}

#[test]
fn first_taken_when_names_exist_should_return_the_first_of_them() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("Data")).expect("the folder can be made");
    let items = NewItem::parse_list("Order.cs, Data/", true).expect("the names are good");

    // Act
    let taken = first_taken(root.path(), &items).map(|error| error.to_string());

    // Assert
    assert_eq!(taken.as_deref(), Some("Data already exists here."));
    assert!(first_taken(&root.path().join("gone"), &items).is_none());
}

#[test]
fn first_free_name_when_names_are_taken_should_skip_them() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(root.path().join("File1.txt"), "").expect("the file can be written");

    // Act
    let name = first_free_name(root.path(), |number| format!("File{number}.txt"));

    // Assert
    assert_eq!(name.as_deref(), Some("File2.txt"));
}

/// Makes `link` lead to `folder`. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(windows)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    let status = Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, folder]).stdout(Stdio::null()).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("mklink did not work")) }
}

/// Makes `link` lead to `folder`.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    symlink(folder, link)
}

/// Covers FILEOP-212, GITBASE-098 and MCPOPTIONS-059 for a link with an ordinary name, which only the disk can tell: nothing is made behind it for an agent.
#[test]
fn advance_when_the_folder_is_a_link_to_a_closed_place_should_make_nothing_for_an_agent() {
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let each_kind = || [named("post-commit"), named("more/"), WantedItems::FirstFreeFolder];
    let cases = each_kind().map(|wanted| (wanted, false)).into_iter().chain(each_kind().map(|wanted| (wanted, true)));

    for (wanted, is_outside) in cases {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let hooks = root.path().join(".git").join("hooks");
        let (target, refusal) = if is_outside { (elsewhere.path(), OUTSIDE) } else { (hooks.as_path(), GIT_FOLDER_REFUSAL) };
        fs::create_dir_all(target).expect("the folder can be made");
        link_folder(target, &root.path().join("Linked")).expect("the link can be made");
        let case = format!("{wanted:?}, outside: {is_outside}");
        let access = of_an_agent(root.path());
        let mut creation = ItemCreation::new(root.path().join("Linked"), wanted, access, Arc::default(), WorkInProgress::default());

        // Act
        let end = finish(&mut creation);

        // Assert
        assert!(matches!(&end, CreationEnd::Failed(failure) if failure.message == refusal), "case: {case}: {end:?}");
        assert_eq!(fs::read_dir(target).expect("the folder can be read").count(), 0, "case: {case}");
    }
}
