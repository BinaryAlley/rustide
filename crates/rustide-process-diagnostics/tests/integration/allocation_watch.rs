//! Integration tests for listening to what a program allocates.

use std::{sync::mpsc::Receiver, time::Duration};

use proptest::{collection, prelude::*};
use rustide_process_diagnostics::{
    AllocationEvent, ProcessDiagnosticsError, SessionClock, ToldMethods,
    fixtures::{FakeAllocationTrace, FakeHeapRequest, FakeHeapRuntime, FakeTrace, FakeTraceEvent},
};

/// How long is waited for what always comes in the end. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(60);
/// A type that is allocated.
const ORDER: (u64, &str) = (0x100, "Shop.Order");

/// Returns the next event of a watch.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn next(events: &Receiver<AllocationEvent>) -> AllocationEvent {
    events.recv_timeout(PATIENCE).expect("the watch goes on or ends")
}

/// Returns the names of the methods in `told`.
fn names(told: &ToldMethods) -> Vec<&str> {
    told.methods.iter().map(|method| method.name.as_str()).collect()
}

/// Returns a stream with one allocation, which has calls.
fn one_allocation() -> FakeTrace {
    let stacks = FakeAllocationTrace::stacks(FakeTrace::STACK_ID, &[&[0x1001]]);
    FakeAllocationTrace::begin().with_object("StackBlock", &stacks).with_events(&[FakeAllocationTrace::regular(1, ORDER, 100_000)])
}

/// Returns the event that names the method `name`.
fn method(kind: u32, name: &str) -> FakeTraceEvent {
    FakeAllocationTrace::method(kind, 1, (0x1000, 0x40), ("Shop.Cart", name))
}

/// Covers MEMPROF-097: the program is asked for its samples in the way that the specification says, never has to wait, and each sample is told.
#[test]
fn start_when_the_program_allocates_should_tell_the_samples() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&[]).with_allocations(one_allocation());

    // Act
    let (_watch, events) = runtime.watch_allocations(&SessionClock::start(), false);
    let first = next(&events);
    let told = (0..20).map(|_| next(&events)).find_map(|event| if let AllocationEvent::Allocated(told) = event { Some(told) } else { None });

    // Assert
    assert_eq!(first, AllocationEvent::Listening);
    assert_eq!(told.map(|told| (told.samples.len(), told.stacks)), Some((1, vec![vec![0x1000]])));
    let is_as_specified = |request: &FakeHeapRequest| {
        matches!(
            request,
            FakeHeapRequest::Collect { buffer_megabytes: 64, waits_for_room: false, describes_code: false, keywords: 0x800_0000_0001, level: 5, .. }
        )
    };
    assert!(runtime.requests().iter().any(is_as_specified), "{:?}", runtime.requests());
}

/// Covers MEMPROF-098: the methods from before are told at once, those that are compiled later when that happens, and all of them again when calls have no
/// name.
#[test]
fn start_when_calls_have_no_name_should_ask_for_all_methods_again() {
    for has_unknown_methods in [true, false] {
        // Arrange
        let present = [method(FakeAllocationTrace::METHOD_KIND, "Compiled")];
        let end = [method(FakeAllocationTrace::METHOD_THERE_KIND, "There")];
        let runtime = FakeHeapRuntime::telling(&[]).with_methods(&present, &end);

        // Act
        let (watch, events) = runtime.watch_allocations(&SessionClock::start(), has_unknown_methods);
        let mut told = Vec::new();
        let mut complete_count = 0;
        let wanted_count = if has_unknown_methods { 3 } else { 1 };
        while complete_count < wanted_count {
            match next(&events) {
                AllocationEvent::MethodsTold(methods) => told.extend(names(&methods).into_iter().map(str::to_owned)),
                AllocationEvent::MethodsComplete => complete_count += 1,
                AllocationEvent::Listening | AllocationEvent::Allocated(_) | AllocationEvent::ChosenAtRandom => {}
                event @ (AllocationEvent::MethodsEnded(_) | AllocationEvent::Ended(_)) => panic!("it goes on: {event:?}"),
            }
        }
        // The stream that is open then names what is compiled now, and is stopped only when there is a reason.
        let requests = runtime.requests_when(|requests| requests.iter().filter(|request| request.is_for_methods()).count() > wanted_count);

        // Assert
        assert_eq!(told.iter().filter(|name| *name == "There").count(), wanted_count, "{told:?}");
        assert!(told.iter().any(|name| name == "Compiled"), "{told:?}");
        assert!(
            requests.iter().filter(|request| request.is_for_methods()).all(|request| matches!(request, FakeHeapRequest::Collect { describes_code: true, .. })),
            "{requests:?}"
        );
        drop(watch);
    }
}

/// Covers MEMPROF-097: nobody has to wait for the end, and the runtime is told to stop both streams.
#[test]
fn drop_when_the_runtime_listens_should_stop_everything() {
    // Arrange
    let present = [method(FakeAllocationTrace::METHOD_KIND, "Compiled")];
    let runtime = FakeHeapRuntime::telling(&[]).with_allocations(one_allocation()).with_methods(&present, &[]);
    let (watch, events) = runtime.watch_allocations(&SessionClock::start(), false);
    while next(&events) != AllocationEvent::MethodsComplete {}
    // The next stream with methods is there once it has told one.
    while !matches!(next(&events), AllocationEvent::MethodsTold(_)) {}

    // Act
    drop(watch);
    let is_everything_stopped = |requests: &[FakeHeapRequest]| {
        requests.iter().all(|request| match request {
            FakeHeapRequest::Collect { session: Some(session), .. } => requests.contains(&FakeHeapRequest::Stop(*session)),
            FakeHeapRequest::Collect { session: None, .. } | FakeHeapRequest::Stop(_) | FakeHeapRequest::Nonsense(_) => true,
        })
    };
    let requests = runtime.requests_when(is_everything_stopped);

    // Assert
    assert!(is_everything_stopped(&requests), "{requests:?}");
    assert!(runtime.is_left_alone(), "both threads end");
}

/// Covers MEMPROF-097: a watch that cannot go on says why, once.
#[test]
fn start_when_the_runtime_cannot_tell_should_end_with_the_reason() {
    // Arrange
    let ended = FakeHeapRuntime::telling(&[]);
    ended.end();
    let nonsense = FakeAllocationTrace::begin().with_object("StackBlock", &[0xFF; 8]);
    let cases = [
        ("the program has ended", ended),
        ("nobody listens", FakeHeapRuntime::not_listening().with_begin_limit(Duration::ZERO)),
        ("the stream makes no sense", FakeHeapRuntime::telling(&[]).with_allocations(nonsense)),
    ];

    for (case, runtime) in cases {
        // Act
        let (_watch, events) = runtime.watch_allocations(&SessionClock::start(), false);
        let told: Vec<_> = events.iter().collect();

        // Assert
        let ends = told.iter().filter_map(|event| if let AllocationEvent::Ended(error) = event { Some(error) } else { None }).collect::<Vec<_>>();
        let is_expected = match ends.as_slice() {
            [ProcessDiagnosticsError::RuntimeStopped] => case == "the program has ended",
            [ProcessDiagnosticsError::NoRuntime { .. }] => case == "nobody listens",
            [ProcessDiagnosticsError::Unreadable { .. }] => case == "the stream makes no sense",
            _ => false,
        };
        assert!(is_expected, "case: {case}: {told:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Covers MEMPROF-124: whatever a runtime sends in the place of stacks and samples, the watch goes on or ends without a panic.
    #[test]
    fn start_when_the_runtime_sends_nonsense_should_always_end_or_go_on(
        stacks in collection::vec(any::<u8>(), 0..80),
        payload in collection::vec(any::<u8>(), 0..80),
        is_random in any::<bool>(),
    ) {
        // Arrange
        let kind = if is_random { FakeAllocationTrace::RANDOM_KIND } else { FakeAllocationTrace::REGULAR_KIND };
        let trace = FakeAllocationTrace::begin().with_object("StackBlock", &stacks).with_events(&[FakeTraceEvent { kind, ticks: 1, payload }]);
        let runtime = FakeHeapRuntime::telling(&[]).with_allocations(trace);

        // Act
        let (watch, events) = runtime.watch_allocations(&SessionClock::start(), false);
        let is_told = events.recv_timeout(PATIENCE).is_ok();
        drop(watch);

        // Assert
        prop_assert!(is_told);
        prop_assert!(runtime.is_left_alone());
    }
}
