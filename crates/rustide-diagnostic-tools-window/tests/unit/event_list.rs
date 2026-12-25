use std::path::PathBuf;

use rustide_theme::Theme;
use rustide_user_interface::ListRows as _;

use super::*;
use crate::{
    event_log::EventLog,
    pause::{EventPlace, PauseKind},
    session_event::{EventKind, NewEvent},
    session_time::SessionTime,
};

/// Covers DIAGTOOLS-070, DIAGTOOLS-072: every row has a cell for each column, and a cell that is cut off has its whole text for the tooltip, except in the
/// row with the link.
#[test]
fn event_list_content_when_a_row_has_a_link_should_have_no_text_for_it() {
    // Arrange
    let content = event_list_content(&Theme::dark().metrics);
    let mut log = EventLog::default();
    log.push(NewEvent {
        kind: EventKind::Pause(PauseKind::Step),
        time: SessionTime::from_milliseconds(2_000.0),
        duration: Some(1_000.0),
        thread: Some(7),
        text: String::new(),
        place: Some(EventPlace { file: PathBuf::from("Orders.cs"), line: 21 }),
    });

    // Act
    let rows = log.rows(None, Some(0)).with_present(Some(0));

    // Assert
    assert_eq!(rows.row_count(), 2);
    assert!((0..2).all(|row| (content.cells)(&rows, row).len() == content.columns.len()));
    assert_eq!((content.full_text)(&rows, 0, "event").as_deref(), Some("Step: Orders.cs line 21"));
    assert_eq!((content.full_text)(&rows, 1, "event"), None);
    assert_eq!((content.full_text)(&rows, 0, "no-column"), None);
}
