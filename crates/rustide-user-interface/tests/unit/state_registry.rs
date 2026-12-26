//! Unit tests for [`StateRegistry`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{App, Task, TestAppContext};
use serde_json::json;

use crate::{LongStateReader, StatePart, StatePreparation, StateRegistry};

/// The parts that the reader of a long state was asked for, in order.
type AskedParts = Rc<RefCell<Vec<StatePart>>>;

/// Returns a reader of a long state that answers with the start of the part it is asked for, and the parts it was asked for.
fn recording_reader() -> (LongStateReader, AskedParts) {
    let asked = AskedParts::default();
    let recorded = Rc::clone(&asked);
    let reader: LongStateReader = Rc::new(move |_: &App, part: StatePart| {
        recorded.borrow_mut().push(part);
        json!({ "firstItem": part.start() })
    });
    (reader, asked)
}

#[test]
fn register_when_ids_are_new_should_list_them_sorted_and_read_them() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let registered = context.update(|app| {
        StateRegistry::register(app, "test.second", "The second.", Rc::new(|_| json!(2)))?;
        StateRegistry::register(app, "test.first", "The first.", Rc::new(|_| json!({ "value": 1 })))
    });

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.read(StateRegistry::states), [("test.first", "The first."), ("test.second", "The second.")]);
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.first")), Some(json!({ "value": 1 })));
}

#[test]
fn register_when_id_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StateRegistry::register(app, "test.state", "First.", Rc::new(|_| json!(1)))).expect("the id is new");

    // Act
    let second = context.update(|app| StateRegistry::register(app, "test.state", "Second.", Rc::new(|_| json!(2))));

    // Assert
    assert_eq!(second, Err("test.state"));
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.state")), Some(json!(1)));
}

#[test]
fn read_when_nothing_is_registered_should_return_none() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let value = context.read(|app| StateRegistry::read(app, "test.missing"));

    // Assert
    assert_eq!(value, None);
    assert_eq!(context.read(StateRegistry::states), []);
}

/// Covers LONGSTATE-001 and LONGSTATE-040.
#[test]
fn register_long_when_id_is_new_should_list_it_with_the_others_and_tell_that_it_is_long() {
    // Arrange
    let context = TestAppContext::single();
    let (reader, _asked) = recording_reader();
    context.update(|app| StateRegistry::register(app, "test.whole", "A whole state.", Rc::new(|_| json!(1)))).expect("the id is new");

    // Act
    let registered = context.update(|app| StateRegistry::register_long(app, "test.long", "A long state.", reader));

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.read(StateRegistry::states), [("test.long", "A long state."), ("test.whole", "A whole state.")]);
    let long = ["test.long", "test.whole", "test.missing"].map(|id| context.read(|app| StateRegistry::is_long(app, id)));
    assert_eq!(long, [true, false, false]);
}

/// Covers LONGSTATE-001: whole and long states share their identifiers.
#[test]
fn register_long_when_id_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    let (first_reader, _first_asked) = recording_reader();
    context.update(|app| StateRegistry::register(app, "test.whole", "First.", Rc::new(|_| json!(1)))).expect("the id is new");
    context.update(|app| StateRegistry::register_long(app, "test.long", "First.", first_reader)).expect("the id is new");
    let (late_reader, late_asked) = recording_reader();

    // Act
    let over_whole = context.update(|app| StateRegistry::register_long(app, "test.whole", "Second.", Rc::clone(&late_reader)));
    let over_long = context.update(|app| StateRegistry::register_long(app, "test.long", "Second.", late_reader));
    let whole_over_long = context.update(|app| StateRegistry::register(app, "test.long", "Second.", Rc::new(|_| json!(2))));

    // Assert
    assert_eq!((over_whole, over_long, whole_over_long), (Err("test.whole"), Err("test.long"), Err("test.long")));
    assert_eq!(context.read(StateRegistry::states), [("test.long", "First."), ("test.whole", "First.")]);
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.whole")), Some(json!(1)));
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.long")), Some(json!({ "firstItem": 0 })));
    assert_eq!(late_asked.borrow().as_slice(), []);
}

/// Covers LONGSTATE-011: a read that names no part gets the first one, not the whole list.
#[test]
fn read_when_the_state_is_long_should_ask_its_reader_once_for_the_default_part() {
    // Arrange
    let context = TestAppContext::single();
    let (reader, asked) = recording_reader();
    context.update(|app| StateRegistry::register_long(app, "test.long", "A long state.", reader)).expect("the id is new");

    // Act
    let value = context.read(|app| StateRegistry::read(app, "test.long"));

    // Assert
    assert_eq!(value, Some(json!({ "firstItem": 0 })));
    assert_eq!(asked.borrow().as_slice(), [StatePart::new(None, None)]);
}

/// Covers LONGSTATE-010, LONGSTATE-012 and LONGSTATE-030: the reader is asked once, for no more than it may return.
#[test]
fn read_part_when_the_state_is_long_should_ask_its_reader_once_for_that_part() {
    // Arrange
    let context = TestAppContext::single();
    let (reader, asked) = recording_reader();
    context.update(|app| StateRegistry::register_long(app, "test.long", "A long state.", reader)).expect("the id is new");

    // Act
    let value = context.read(|app| StateRegistry::read_part(app, "test.long", StatePart::new(Some(40), Some(5_000))));

    // Assert
    assert_eq!(value, Some(json!({ "firstItem": 40 })));
    assert_eq!(asked.borrow().iter().map(|part| (part.start(), part.count())).collect::<Vec<_>>(), [(40, 1_000)]);
}

/// Covers LONGSTATE-003: a state that is not long is never read in parts.
#[test]
fn read_part_when_no_long_state_has_the_id_should_return_none_without_reading_anything() {
    // Arrange
    let context = TestAppContext::single();
    let reads = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&reads);
    let whole_reader = Rc::new(move |_: &App| {
        *counted.borrow_mut() += 1;
        json!(1)
    });
    let before_any = context.read(|app| StateRegistry::read_part(app, "test.whole", StatePart::default()));
    context.update(|app| StateRegistry::register(app, "test.whole", "A whole state.", whole_reader)).expect("the id is new");

    // Act
    let values = ["test.whole", "test.missing"].map(|id| context.read(|app| StateRegistry::read_part(app, id, StatePart::default())));

    // Assert
    assert_eq!((before_any, values), (None, [None, None]));
    assert_eq!(*reads.borrow(), 0);
}

/// What an agent reads can need a look at the disk first, which the user interface thread may not take (COMPARE-105).
#[test]
fn prepare_when_a_preparation_is_set_should_end_when_that_ends() {
    // Arrange
    let context = TestAppContext::single();
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    let preparation: StatePreparation = Rc::new(move |app: &mut App| {
        let done = Rc::clone(&counted);
        app.spawn(async move |_| done.set(done.get() + 1))
    });
    context.update(|app| {
        StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!(1))).expect("the id is new");
        StateRegistry::set_preparation(app, "test.state", preparation);
    });

    // Act
    let preparing: Task<()> = context.update(|app| StateRegistry::prepare(app, "test.state"));

    // Assert
    context.foreground_executor().block_test(preparing);
    assert_eq!(count.get(), 1);
}

#[test]
fn prepare_when_there_is_nothing_to_prepare_should_be_done_at_once() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!(1)))).expect("the id is new");

    for id in ["test.state", "test.unknown"] {
        // Act
        let preparing = context.update(|app| StateRegistry::prepare(app, id));

        // Assert
        assert!(preparing.is_ready(), "case: {id}");
    }
}
