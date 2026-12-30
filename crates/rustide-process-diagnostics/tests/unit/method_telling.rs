//! Unit tests for [`MethodTelling`].

use crate::{
    RuntimeMethodId,
    fixtures::{FakeAllocationTrace, FakeTrace, FakeTraceEvent},
    method_telling::MethodTelling,
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// Takes in all of `trace`, and returns what holds it, with why it has ended.
fn take_all(trace: FakeTrace) -> (MethodTelling, TraceEnd) {
    let bytes = trace.into_bytes();
    let mut rest = bytes.as_slice();
    let mut reader = TraceObjectReader::new(move |buffer: &mut [u8]| {
        let (now, later) = rest.split_at(rest.len().min(buffer.len()));
        buffer[..now.len()].copy_from_slice(now);
        rest = later;
        if now.is_empty() { Err(TraceEnd::Closed) } else { Ok(now.len()) }
    });
    let mut telling = MethodTelling::default();
    loop {
        if let Err(end) = reader.next_object().and_then(|object| telling.take(&object)) {
            return (telling, end);
        }
    }
}

/// Covers MEMPROF-098: a method that is compiled now and one that was there before are told in the same way.
#[test]
fn take_when_methods_are_named_should_tell_where_their_code_is() {
    // Arrange
    let events = [
        FakeAllocationTrace::method(FakeAllocationTrace::METHOD_KIND, 1, (0x1000, 0x40), ("Shop.Cart", "Add")),
        FakeAllocationTrace::method(FakeAllocationTrace::METHOD_THERE_KIND, 2, (0x2000, 0x80), ("Shop.Cart", "Remove")),
    ];

    // Act
    let (mut telling, _) = take_all(FakeAllocationTrace::begin().with_events(&events));
    let told = telling.take_told();

    // Assert
    let methods = told.methods.iter().map(|method| (method.id, method.start, method.length, method.type_name.as_str(), method.name.as_str()));
    let expected = [(RuntimeMethodId::new(1), 0x1000, 0x40, "Shop.Cart", "Add"), (RuntimeMethodId::new(2), 0x2000, 0x80, "Shop.Cart", "Remove")];
    assert_eq!(methods.collect::<Vec<_>>(), expected);
    assert!(telling.take_told().is_empty(), "nothing is told twice");
}

/// Covers MEMPROF-098: of the path of a module only the name of its file is told, never a folder.
#[test]
fn take_when_a_module_has_a_path_should_tell_only_the_name_of_the_file() {
    // Arrange
    let paths = [(r"C:\Users\somebody\Shop.Core.dll", "Shop.Core"), ("/home/somebody/shop", "shop"), ("", ""), (r"C:\Folder.dll\", "")];

    for (path, expected) in paths {
        for kind in [FakeAllocationTrace::MODULE_KIND, FakeAllocationTrace::MODULE_THERE_KIND] {
            // Act
            let (mut telling, _) = take_all(FakeAllocationTrace::begin().with_events(&[FakeAllocationTrace::module(kind, path)]));

            // Assert
            assert_eq!(telling.take_told().modules.iter().map(|module| module.name.as_str()).collect::<Vec<_>>(), [expected], "path: {path}");
        }
    }
}

/// Covers MEMPROF-124: an event that is cut off ends the stream, and nothing panics.
#[test]
fn take_when_an_event_is_cut_off_should_say_so() {
    for kind in [FakeAllocationTrace::METHOD_KIND, FakeAllocationTrace::MODULE_KIND] {
        // Arrange
        let event = FakeTraceEvent { kind, ticks: 1, payload: vec![1; 21] };

        // Act
        let (_, end) = take_all(FakeAllocationTrace::begin().with_events(&[event]));

        // Assert
        assert!(matches!(end, TraceEnd::Unreadable(_)), "kind: {kind}: {end:?}");
    }
}
