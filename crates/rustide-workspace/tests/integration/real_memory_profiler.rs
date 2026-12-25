//! An end-to-end test with the .NET SDK: two snapshots of a small program of our own that has grown between them. It needs no network. Run
//! `build/install-tools.ps1` first, which installs the SDK, and dot-source `build/environment.ps1`.

use std::{
    env, fs,
    io::{BufRead as _, BufReader, Write as _},
    path::PathBuf,
    process::{Command, Stdio},
};

use rustide_heap_snapshot::{AnalysisProgress, RootKind, SortDirection};
use rustide_platform::ProcessTree;
use rustide_process_diagnostics::SessionClock;
use rustide_workspace::{
    MemoryComparisonState, MemoryProfiler, MemorySnapshotState, ObjectListColumn, ProfiledProgram, ProgramListingEvent, fixtures::FakeMemoryProfiler,
};
use tempfile::TempDir;

use super::real_debugger::build_program_of;

/// A program that has 100 orders. With each line of its input it gets 1,000 more, each with 200 bytes of its own, and it ends with its input.
const PROGRAM: &str = r#"
using System;
using System.Collections.Generic;

namespace Shop;

class Order { public byte[] Lines = new byte[200]; }

static class Orders { public static List<Order> Open = new(); }

static class Program
{
    static void Add(int count) { for (var index = 0; index < count; index++) Orders.Open.Add(new Order()); }

    static void Main()
    {
        Add(100);
        Console.WriteLine("ready");
        while (Console.ReadLine() is not null) { Add(1000); Console.WriteLine("ready"); }
    }
}
"#;

/// Covers MEMPROF-011, MEMPROF-032, MEMPROF-041, MEMPROF-050, MEMPROF-055, MEMPROF-056 and MEMPROF-100.
#[test]
fn compare_when_a_real_program_has_grown_should_show_what_has_grown_and_what_holds_it() {
    // Arrange
    let (folder, temporary) = (TempDir::new().expect("a folder can be created"), TempDir::new().expect("a folder can be created"));
    let (_, assembly) = build_program_of(PROGRAM, folder.path()).expect("the program can be built");
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let mut child = Command::new(dotnet).arg(&assembly).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("the program can be started");
    let mut input = child.stdin.take().expect("the input is a pipe");
    let mut lines = BufReader::new(child.stdout.take().expect("the output is a pipe")).lines();
    assert!(matches!(lines.next(), Some(Ok(line)) if line == "ready"));
    let profiler = MemoryProfiler::start(temporary.path().to_owned());
    let listing = profiler.list_programs(ProcessTree::has_started);
    let mut program: Option<ProfiledProgram> = None;
    while let Ok(event) = listing.events().recv_blocking() {
        match event {
            ProgramListingEvent::Listed(programs) => program = programs.into_iter().find(|running| running.process_id == child.id()),
            ProgramListingEvent::Named { process_id, name } => {
                if let Some(program) = program.as_mut().filter(|program| program.process_id == process_id) {
                    program.name = name;
                }
            }
            ProgramListingEvent::Failed { reason } => panic!("{reason}"),
        }
    }
    let program = program.expect("the program is in the list");
    let name = program.name.clone();
    let mut session = profiler.begin_session(program, &SessionClock::start());

    // Act
    let first = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    writeln!(input, "more").expect("the program reads");
    assert!(matches!(lines.next(), Some(Ok(line)) if line == "ready"));
    let second = session.take_snapshot().expect("a second snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    let states: Vec<_> = session.snapshots().iter().map(|snapshot| snapshot.state().clone()).collect();
    let compared = session.compare(first, second);
    FakeMemoryProfiler::settle(&profiler, &mut session);
    drop(input);
    let end = child.wait().expect("the program ends");

    // Assert
    assert_eq!((name.as_str(), end.success(), compared), ("Shop.App.dll", true, Ok(())));
    assert_eq!(states, [MemorySnapshotState::Complete, MemorySnapshotState::Complete]);
    assert_eq!(fs::read_dir(temporary.path()).map(Iterator::count).ok(), Some(0));
    let heap = session.snapshot(second).and_then(|snapshot| snapshot.heap()).expect("the snapshot can be opened");
    let MemoryComparisonState::Finished(rows) = session.comparison().expect("the comparison is there").state() else { panic!("it is not finished") };
    let is_order = |row: &&rustide_heap_snapshot::TypeComparison| {
        row.type_after.and_then(|number| heap.type_at(number)).is_some_and(|kind| kind.name.as_deref() == Some("Shop.Order"))
    };
    let orders = rows.iter().find(is_order).expect("the orders are compared");
    assert_eq!((orders.before.object_count, orders.after.object_count, orders.object_difference()), (100, 1_100, 1_000));
    let largest = rows.first().expect("something has grown");
    // Their arrays. The program can have let go of some others meanwhile, so that their number is not known.
    assert!(largest.byte_difference() >= 200_000 && largest.byte_difference() > orders.byte_difference(), "{largest:?}");
    let progress = AnalysisProgress::default();
    let order_type = orders.type_after.expect("the type is in the newer snapshot");
    let objects = heap.objects_of_type(order_type, ObjectListColumn::RetainedSize, SortDirection::Descending, &progress).expect("all is known");
    let order = *objects.first().expect("there are orders");
    assert!(heap.retained_size_of(order).is_some_and(|size| size >= heap.size_of(order) + 200));
    let paths = heap.what_holds(order, &progress).expect("the dominators are known");
    // An order, the array of the list and the list, which the static field holds: a field of a generic list is no root of its own.
    let top = paths.ways.first().and_then(|way| way.last()).or_else(|| paths.shared.last()).copied().expect("something holds the order");
    let names: Vec<_> = paths.shared.iter().filter_map(|object| heap.type_at(heap.type_of(*object)?)?.name.as_deref()).collect();
    assert!(names.iter().any(|shown| shown.contains("List")), "{names:?}");
    let roots = heap.roots_of(top).expect("the roots are known");
    assert!(roots.iter().any(|root| root.kind == RootKind::StaticField), "{roots:?}");
}
