use std::path::PathBuf;

use rustide_user_interface::ListRows as _;

use super::*;
use crate::{
    event_rows::EventRowKey,
    pause::{EventPlace, PauseKind},
    session_time::SessionTime,
};

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Returns an event of `kind` at `time` with `text`, in the file `Orders.cs` when it is a pause.
fn event(kind: EventKind, time: f64, text: &str) -> NewEvent {
    let place = matches!(kind, EventKind::Pause(_)).then(|| EventPlace { file: PathBuf::from("Orders.cs"), line: 20 });
    NewEvent { kind, time: at(time), duration: place.is_some().then_some(5_167.0), place, thread: Some(24_060), text: text.to_owned() }
}

/// Returns a log with a breakpoint, an exception and an output, a second apart.
fn log() -> EventLog {
    let mut log = EventLog::default();
    log.push(event(EventKind::Pause(PauseKind::Breakpoint), 1_000.0, ""));
    log.push(event(EventKind::Exception, 2_000.0, "Shop.CartException: the cart is empty"));
    log.push(event(EventKind::Output, 3_000.0, "total 12"));
    log
}

/// Returns what the column Event says in each row of `log` without a selection.
fn titles(log: &EventLog) -> Vec<String> {
    let rows = log.rows(None, None);
    (0..rows.row_count()).filter_map(|position| rows.event(position)).map(SessionEvent::title).collect()
}

/// Covers DIAGTOOLS-070, DIAGTOOLS-071, DIAGTOOLS-073: the oldest event is the first, and each says its kind and what it is about.
#[test]
fn rows_when_nothing_is_filtered_should_list_all_from_the_oldest_on() {
    assert_eq!(titles(&log()), ["Breakpoint: Orders.cs line 20", "Exception: Shop.CartException: the cart is empty", "Output: total 12"]);
}

/// Covers DIAGTOOLS-074: the kinds that have events are counted, and one that is switched off is not listed; pauses are no such kind.
#[test]
fn toggle_kind_when_called_should_hide_and_show_that_kind() {
    // Arrange
    let mut log = log();
    assert_eq!(log.kinds().collect::<Vec<_>>(), [(FilterKind::Exception, 1, true), (FilterKind::Output, 1, true)]);

    // Act
    log.toggle_kind(FilterKind::Exception);

    // Assert
    assert_eq!(titles(&log), ["Breakpoint: Orders.cs line 20", "Output: total 12"]);
    assert_eq!(log.kinds().next(), Some((FilterKind::Exception, 1, false)));

    // Act
    log.toggle_kind(FilterKind::Exception);

    // Assert
    assert_eq!(titles(&log).len(), 3);
}

/// Covers DIAGTOOLS-075: the search looks into every column whatever the capitals, also at events that come later.
#[test]
fn search_when_a_text_is_given_should_look_into_all_columns() {
    let cases = [("CART", 1), ("24060", 3), ("5,167", 1), ("2.00s", 1), ("orders.cs LINE", 1), ("nowhere", 0), ("", 3)];
    for (text, expected) in cases {
        // Arrange
        let mut log = log();

        // Act
        log.search(text);

        // Assert
        assert_eq!(titles(&log).len(), expected, "{text}");
    }
    // Arrange
    let mut log = log();
    log.search("total");

    // Act
    log.push(event(EventKind::Output, 4_000.0, "Total 13"));
    log.push(event(EventKind::Output, 5_000.0, "nothing"));

    // Assert
    assert_eq!(titles(&log), ["Output: total 12", "Output: Total 13"]);
}

/// Covers DIAGTOOLS-034: only the events of the selection are listed and counted.
#[test]
fn rows_when_a_stretch_is_selected_should_hold_its_events_only() {
    // Arrange
    let (log, stretch) = (log(), TimeSpan::new(at(1_500.0), at(2_500.0)));

    // Act
    let rows = log.rows(Some(stretch), None);

    // Assert
    assert_eq!(rows.row_count(), 1);
    assert_eq!(rows.event(0).map(SessionEvent::number), Some(1));
    assert_eq!((log.count_in(Some(stretch)), log.count_in(None)), (1, 3));
}

/// Covers DIAGTOOLS-072: below the selected event that has a place stands the row with its link, and the places of all rows are right.
#[test]
fn rows_when_a_pause_is_selected_should_have_a_row_with_its_link() {
    // Arrange
    let log = log();

    // Act
    let (with_place, without_place) = (log.rows(None, Some(0)), log.rows(None, Some(1)));

    // Assert
    let keys: Vec<_> = (0..with_place.row_count()).filter_map(|position| with_place.key_at(position)).collect();
    assert_eq!(keys, [EventRowKey::Event(0), EventRowKey::Link(0), EventRowKey::Event(1), EventRowKey::Event(2)]);
    for (position, key) in keys.into_iter().enumerate() {
        assert_eq!(with_place.position(key), Some(position));
    }
    assert_eq!(with_place.position(EventRowKey::Event(9)), None);
    assert_eq!(with_place.position(EventRowKey::Link(1)), None);
    assert_eq!(without_place.row_count(), 3);
}

/// Covers DIAGTOOLS-076: a limited number of the newest events is kept, and the log says how many it left out; a long text is cut off.
#[test]
fn push_when_very_many_events_come_should_keep_the_newest() {
    // Arrange
    let mut log = EventLog::default();

    // Act
    for _ in 0..EventLog::CAPACITY + 500 {
        log.push(event(EventKind::Output, 1.0, &"é".repeat(5_000)));
    }

    // Assert
    let rows = log.rows(None, None);
    assert_eq!((rows.row_count(), log.left_out()), (EventLog::CAPACITY, 500));
    assert_eq!(rows.event(0).map(SessionEvent::number), Some(500));
    assert!(rows.event(0).is_some_and(|kept| kept.title().chars().count() < 2_000));
    assert_eq!(log.kinds().next(), Some((FilterKind::Output, EventLog::CAPACITY, true)));
}

/// Covers DIAGTOOLS-135: an event is one line, so a line break, also one of two characters, and every other control character in its text is a space.
#[test]
fn push_when_the_text_has_line_breaks_and_control_characters_should_show_spaces() {
    let cases = [
        ("line feed", "one\ntwo"),
        ("carriage return", "one\rtwo"),
        ("both", "one\r\ntwo"),
        ("tab", "one\ttwo"),
        ("escape", "one\u{1b}two"),
        ("next line", "one\u{85}two"),
        ("line separator", "one\u{2028}two"),
        ("paragraph separator", "one\u{2029}two"),
    ];
    for (case, text) in cases {
        // Arrange
        let mut log = EventLog::default();

        // Act
        log.push(event(EventKind::Output, 1.0, text));

        // Assert
        assert_eq!(titles(&log), ["Output: one two"], "case: {case}");
    }
}

/// Covers DIAGTOOLS-135: a text that was cut has one more sign that says so, and one that just fits has none.
#[test]
fn push_when_the_text_is_too_long_should_end_it_with_a_sign_that_says_so() {
    for (length, end) in [(TEXT_LIMIT - 1, ""), (TEXT_LIMIT, ""), (TEXT_LIMIT + 1, "\u{2026}"), (TEXT_LIMIT * 3, "\u{2026}")] {
        // Arrange
        let mut log = EventLog::default();

        // Act
        log.push(event(EventKind::Output, 1.0, &"\u{e9}".repeat(length)));

        // Assert
        assert_eq!(titles(&log), [format!("Output: {}{end}", "\u{e9}".repeat(length.min(TEXT_LIMIT)))], "{length}");
    }
}
