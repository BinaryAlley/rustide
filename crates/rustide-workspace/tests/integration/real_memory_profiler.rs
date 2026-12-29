//! End-to-end tests with the .NET SDK: snapshots of small programs of our own. They need no network. Run `build/install-tools.ps1` first, which installs the
//! SDK, dot-source `build/environment.ps1`, and build the language host with `dotnet build host`, which reads the dumps.

use std::{
    collections::BTreeSet,
    env, fs,
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use rustide_heap_snapshot::{AnalysisProgress, ObjectNumber, RootKind, SortDirection, TypeNumber};
use rustide_platform::ProcessTree;
use rustide_process_diagnostics::SessionClock;
use rustide_workspace::{
    HeapSet, HostLaunchOptions, KeptHeap, MemoryComparisonState, MemoryProfiler, MemorySnapshotState, ObjectListColumn, ProfiledProgram, ProgramListingEvent,
    WantedSet, fixtures::FakeMemoryProfiler,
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

/// A program with texts and values that are known: two equal texts that were made while it ran, a customer with one of them, and a text that nothing holds.
const PROGRAM_WITH_TEXTS: &str = r#"
using System;
using System.Runtime.CompilerServices;

namespace Shop;

class Customer { public string Name = ""; public int Age; public bool IsKnown; public Customer? Friend; }

class Forgotten { public string Text = ""; }

static class Kept
{
    public static Customer? First;
    public static string? Copy;
}

static class Program
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    static string Made(char last) => new string('x', 40) + last;

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Build()
    {
        Kept.First = new Customer { Name = Made('a'), Age = 42, IsKnown = true, Friend = new Customer { Age = 7 } };
        Kept.Copy = Made('a');
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void Forget() => GC.KeepAlive(new Forgotten { Text = Made('b') });

    static void Main()
    {
        Build();
        GC.Collect();
        Forget();
        Console.WriteLine("ready");
        Console.ReadLine();
    }
}
"#;

/// Returns the number of the type called `name` in `heap`.
fn type_called(heap: &KeptHeap, name: &str) -> Option<TypeNumber> {
    let place = heap.types().iter().position(|kind| kind.name.as_deref() == Some(name))?;
    Some(TypeNumber::new(u32::try_from(place).ok()?))
}

/// Returns the objects of the type called `name` that `set` of `heap` has.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn objects_called(heap: &KeptHeap, set: &HeapSet, name: &str) -> Vec<ObjectNumber> {
    let progress = AnalysisProgress::default();
    let number = type_called(heap, name).expect("the type is known");
    let chosen = heap.choose(&WantedSet::OfType(set.clone(), number), &progress).expect("nobody cancels");
    heap.objects_of_set(&chosen.set, ObjectListColumn::Size, SortDirection::Ascending, &progress).expect("nobody cancels")
}

/// Covers MEMPROF-084, MEMPROF-104, MEMPROF-105, MEMPROF-106, MEMPROF-113 and MEMPROF-114 with a real runtime, its dump and the real host: the texts and values
/// that the program has made are there, equal texts are found, and what nothing holds is a set of its own.
#[test]
fn take_snapshot_with_contents_when_a_real_program_runs_should_read_its_texts_and_values() {
    // Arrange
    let (folder, temporary) = (TempDir::new().expect("a folder can be created"), TempDir::new().expect("a folder can be created"));
    let (_, assembly) = build_program_of(PROGRAM_WITH_TEXTS, folder.path()).expect("the program can be built");
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let host = HostLaunchOptions::new(dotnet.clone(), env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from));
    let mut child = Command::new(dotnet).arg(&assembly).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("the program can be started");
    let input = child.stdin.take().expect("the input is a pipe");
    let mut lines = BufReader::new(child.stdout.take().expect("the output is a pipe")).lines();
    assert!(matches!(lines.next(), Some(Ok(line)) if line == "ready"));
    let profiler = MemoryProfiler::start_with_host(temporary.path().to_owned(), host);
    let program = ProfiledProgram { process_id: child.id(), name: "Shop.App".to_owned(), start: None };
    let mut session = profiler.begin_session(program, &SessionClock::start());

    // Act
    let id = session.take_snapshot_with_contents().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(&profiler, &mut session);
    drop(input);
    let end = child.wait().expect("the program ends");

    // Assert
    assert!(end.success());
    let snapshot = session.snapshot(id).expect("the snapshot is there");
    assert_eq!(snapshot.state(), &MemorySnapshotState::Complete);
    let (heap, progress) = (snapshot.heap().expect("the snapshot can be opened"), AnalysisProgress::default());
    let text = format!("{}a", "x".repeat(40));
    let customers = objects_called(heap, &HeapSet::all(), "Shop.Customer");
    assert_eq!(customers.len(), 2);
    let ages: BTreeSet<_> = customers.iter().filter_map(|customer| value_of(heap, *customer, "Age")).collect();
    assert_eq!(ages, BTreeSet::from(["Signed(42)".to_owned(), "Signed(7)".to_owned()]));
    let strings = heap.equal_strings(&HeapSet::all(), &progress).expect("the contents are there");
    let is_ours = |object: &ObjectNumber| heap.values_of(*object).and_then(|values| values.text(0..100)).as_deref() == Some(text.as_str());
    let ours = strings.groups().iter().find(|group| is_ours(&group.first)).expect("the equal texts are found");
    assert_eq!(ours.object_count, 2);
    let not_held = heap.choose(&WantedSet::NotHeld, &progress).expect("nobody cancels").set;
    assert_eq!(objects_called(heap, &HeapSet::all(), "Shop.Forgotten"), Vec::<ObjectNumber>::new());
    assert_eq!(objects_called(heap, &not_held, "Shop.Forgotten").len(), 1);
}

/// Returns the value of the field `name` of `object`, as it is written for a test.
fn value_of(heap: &KeptHeap, object: ObjectNumber, name: &str) -> Option<String> {
    let values = heap.values_of(object)?;
    values.fields().find(|(field, _)| field.name == name).map(|(_, value)| format!("{value:?}"))
}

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
