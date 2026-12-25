//! Integration tests for [`rustide_workspace::MemoryProfiler`] and [`rustide_workspace::ProgramListing`].

use std::{fs, io, iter, process, time::SystemTime};

use rustide_process_diagnostics::{
    SessionClock,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{MemoryProfiler, ProfiledProgram, ProgramListing, ProgramListingEvent, fixtures::FakeMemoryProfiler};
use tempfile::TempDir;

/// Returns everything that `listing` finds out.
fn all_events(listing: &ProgramListing) -> Vec<ProgramListingEvent> {
    iter::from_fn(|| listing.events().recv_blocking().ok()).collect()
}

/// Covers MEMPROF-011 and MEMPROF-145: the list has names, numbers and start times, and nothing of Rustide.
#[test]
fn list_programs_when_programs_run_should_list_all_but_those_of_rustide_by_name() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let runtime = || FakeHeapRuntime::telling(&[]);
    let shop = computer.add_program(20, "Shop", runtime());
    let second_shop = computer.add_program(9, "shop", runtime());
    let bakery = computer.add_program(30, "Bakery", runtime());
    computer.add_program(40, "LanguageHost", runtime());
    computer.add_program(process::id(), "rustide", runtime());

    // Act
    let events = all_events(&computer.start().list_programs(|process_id| process_id == 40));

    // Assert
    assert_eq!(events, [ProgramListingEvent::Listed(vec![bakery, second_shop, shop])]);
}

/// Covers MEMPROF-028 and MEMPROF-039: a program has ended when its process is gone, and also when another program has got its number.
#[test]
fn has_ended_when_the_program_is_gone_or_another_has_its_number_should_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let shop = computer.add_program(20, "Shop", FakeHeapRuntime::telling(&[]));
    let earlier = ProfiledProgram { start: Some(SystemTime::UNIX_EPOCH), ..shop.clone() };
    let profiler = computer.start();

    // Act
    let while_it_runs = (profiler.has_ended(&shop), profiler.has_ended(&earlier));
    computer.end_program(20);
    let afterwards = profiler.has_ended(&shop);

    // Assert
    assert_eq!((while_it_runs, afterwards), ((false, true), true));
}

/// Covers MEMPROF-011: a program that was started with `dotnet` gets the name of its own file.
#[test]
fn list_programs_when_some_were_started_with_dotnet_should_name_them_by_their_files() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    for (process_id, name) in (1..=6).zip(["dotnet", "dotnet", "DOTNET.exe", "dotnet", "Shop", "dotnet"]) {
        computer.add_program(process_id, name, FakeHeapRuntime::telling(&[]));
    }
    computer.set_entry_assembly(1, "/srv/shop/Shop.dll");
    computer.set_entry_assembly(2, r"C:\bakery\Bakery.dll");
    computer.set_entry_assembly(3, "Two\nlines.dll");
    computer.set_entry_assembly(5, "/srv/never-asked.dll");
    computer.set_entry_assembly(6, "/ends/with/slash/");

    // Act
    let events = all_events(&computer.start().list_programs(|_| false));

    // Assert
    let mut names: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProgramListingEvent::Named { process_id, name } => Some((*process_id, name.as_str())),
            ProgramListingEvent::Listed(_) | ProgramListingEvent::Failed { .. } => None,
        })
        .collect();
    names.sort_unstable();
    assert_eq!(names, [(1, "Shop.dll"), (2, "Bakery.dll"), (3, "Two\u{FFFD}lines.dll")]);
    assert!(matches!(events.first(), Some(ProgramListingEvent::Listed(programs)) if programs.len() == 6), "{events:?}");
}

/// Covers MEMPROF-012.
#[test]
fn list_programs_when_the_system_does_not_tell_should_say_why() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.fail_listing(io::ErrorKind::PermissionDenied);

    // Act
    let events = all_events(&computer.start().list_programs(|_| false));

    // Assert
    assert!(matches!(&events[..], [ProgramListingEvent::Failed { reason }] if !reason.is_empty()), "{events:?}");
}

/// Covers MEMPROF-100: what a crash has left is gone before the first snapshot of the next run needs the room.
#[test]
fn start_when_a_crash_has_left_a_snapshot_should_delete_it() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let left = computer.temporary_folder().join("rustide-heap-snapshot-1-0");
    fs::create_dir_all(&left).expect("a folder can be created");
    fs::write(left.join("told.heap"), "left").expect("a file can be written");
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));

    // Act
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
}

/// The real operating system is asked, which has no process with this number.
#[test]
fn begin_session_when_no_such_process_runs_should_have_a_snapshot_that_says_so() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let profiler = MemoryProfiler::start(folder.path().to_owned());
    let program = ProfiledProgram { process_id: u32::MAX - 3, name: "gone".to_owned(), start: None };
    let mut session = profiler.begin_session(program.clone(), &SessionClock::start());

    // Act
    session.take_snapshot().expect("nobody has looked for the process yet");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    let state = session.snapshots().first().map(|snapshot| format!("{:?}", snapshot.state()));
    assert_eq!((state.as_deref(), session.program()), (Some("Failed(ProgramEnded)"), &program));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(0));
}
