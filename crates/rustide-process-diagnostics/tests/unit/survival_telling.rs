//! Unit tests for [`SurvivalTelling`].

use crate::{
    HeapPart, SurvivalError,
    fixtures::{FakeHeapStep, FakeHeapTrace},
    survival_end::SurvivalEnd,
    survival_limits::SurvivalLimits,
    survival_telling::SurvivalTelling,
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// Lets a new telling with `limits` take in all that a runtime sends for `steps`, and returns it, or why it gave up.
fn take_all(limits: &SurvivalLimits, steps: &[FakeHeapStep]) -> Result<SurvivalTelling, SurvivalEnd> {
    let stream = FakeHeapTrace::new(8).with_steps(steps).into_bytes();
    let mut rest = stream.as_slice();
    let mut reader = TraceObjectReader::new(|buffer: &mut [u8]| {
        let count = rest.len().min(buffer.len());
        let (now, later) = rest.split_at(count);
        buffer[..count].copy_from_slice(now);
        rest = later;
        if count == 0 { Err(TraceEnd::Closed) } else { Ok(count) }
    });
    let mut telling = SurvivalTelling::new(limits);
    loop {
        match reader.next_object() {
            Ok(object) => telling.take(&object)?,
            Err(TraceEnd::Closed) => return Ok(telling),
            Err(end) => return Err(end.into()),
        }
    }
}

/// Returns the collection `number` of the youngest objects from the time `ticks` on, in which one stretch survives.
fn young_collection(number: u32, ticks: i64) -> Vec<FakeHeapStep> {
    vec![
        FakeHeapStep::At(ticks),
        FakeHeapStep::blocking_collection(number, 0),
        FakeHeapStep::stretch(HeapPart::Generation0, 0x1000, 0x1000),
        FakeHeapStep::At(ticks + 1),
        FakeHeapStep::staying(0, &[(0x1000, 64)]),
        FakeHeapStep::At(ticks + 2),
        FakeHeapStep::end_of_collection(number, 0),
    ]
}

/// Covers MEMPROF-044: nothing is given before the stream says that nothing older follows, or nothing has come for a while.
#[test]
fn take_when_older_events_can_follow_should_wait_for_them() {
    // Arrange
    let [first, second] = [(1, 100), (2, 200)].map(|(number, ticks)| young_collection(number, ticks));
    let steps = [first, second, vec![FakeHeapStep::At(150), FakeHeapStep::Settled]].concat();

    // Act
    let mut telling = take_all(&SurvivalLimits::default(), &steps).expect("nothing is missing");
    let before = telling.take_finished();
    telling.settle_all().expect("the rest fits");
    let after = telling.take_finished();

    // Assert
    assert_eq!([before, after].map(|finished| finished.iter().map(|collection| collection.number).collect::<Vec<_>>()), [vec![1], vec![2]]);
}

/// Covers MEMPROF-044: a runtime writes the events of each thread together, so those of another thread can arrive after they have happened.
#[test]
fn settle_all_when_another_thread_has_told_survivors_should_go_by_the_times() {
    // Arrange
    let mut steps = young_collection(1, 100);
    let survivors = steps.remove(4);
    steps.extend([FakeHeapStep::OnThread(5), FakeHeapStep::At(101), survivors]);

    // Act
    let mut telling = take_all(&SurvivalLimits::default(), &steps).expect("nothing is missing");
    telling.settle_all().expect("the order of the times is right");

    // Assert
    let finished = telling.take_finished();
    assert_eq!(finished.iter().map(|collection| collection.survivors.len()).collect::<Vec<_>>(), [1]);
}

/// Covers MEMPROF-044: what is missing, comes too late or is too much ends it.
#[test]
fn take_when_the_stream_is_wrong_should_say_why() {
    // Arrange
    let settled = || [young_collection(1, 100), vec![FakeHeapStep::At(500), FakeHeapStep::Settled]].concat();
    let few = SurvivalLimits { maximum_stretches: 2, ..SurvivalLimits::default() };
    let late = [settled(), vec![FakeHeapStep::At(50)], young_collection(2, 50)].concat();
    let lost = [settled(), vec![FakeHeapStep::Lost(1)], young_collection(2, 600)].concat();
    let cases = [
        ("an event has happened before others that count already", SurvivalLimits::default(), late, "Contradiction"),
        ("an event was lost", SurvivalLimits::default(), lost, "EventsLost"),
        ("too much waits", few, young_collection(1, 100), "TooMany"),
    ];

    for (case, limits, steps, expected) in cases {
        // Act
        let result = take_all(&limits, &steps);

        // Assert
        let end = result.err().unwrap_or_else(|| panic!("case: {case}"));
        assert!(matches!(&end, SurvivalEnd::Failed(error) if format!("{error:?}").starts_with(expected)), "case: {case}, {end:?}");
    }
}

/// Covers MEMPROF-039 and MEMPROF-044: each end but the one that somebody wanted has a reason that can be shown.
#[test]
fn into_error_when_nobody_wanted_the_end_should_give_a_reason() {
    let ends = [TraceEnd::Finished, TraceEnd::Closed, TraceEnd::Late, TraceEnd::Unreadable("it is cut off"), TraceEnd::Unwanted];

    // Act
    let errors = ends.map(|end| SurvivalEnd::from(end).into_error());

    // Assert
    assert_eq!(errors[..3], [const { Some(SurvivalError::Stopped) }; 3]);
    assert!(matches!(&errors[3], Some(SurvivalError::Runtime { .. })));
    assert_eq!(errors[4], None);
}
