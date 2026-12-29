//! Unit tests for [`ErrorListRows`] (ERRORLIST-010, ERRORLIST-011).

use rustide_workspace::{ErrorList, ErrorListEntry, ErrorListEntryId, ErrorListSnapshot, Severity};

use super::ErrorListRows;
use crate::{ErrorRowKey, ListRows as _};

/// Returns a list of two errors, one warning and two messages, which are shown in that order.
fn snapshot() -> ErrorListSnapshot {
    let mut list = ErrorList::new();
    list.begin_run("Build", 1);
    for (index, severity) in [Severity::Message, Severity::Error, Severity::Warning, Severity::Error, Severity::Message].into_iter().enumerate() {
        let description = format!("text {index}");
        list.add("Build", ErrorListEntry { severity, code: None, description, project: None, place: None, tool: None, help_address: None, explanation: None });
    }
    list.snapshot()
}

#[test]
fn entry_at_when_severities_are_hidden_should_leave_out_their_entries() {
    use Severity::{Error, Message, Warning};
    let cases: [(&[Severity], &[Severity]); 8] = [
        (&[Error, Warning, Message], &[Error, Error, Warning, Message, Message]),
        (&[Warning, Message], &[Warning, Message, Message]),
        (&[Error, Message], &[Error, Error, Message, Message]),
        (&[Error, Warning], &[Error, Error, Warning]),
        (&[Error], &[Error, Error]),
        (&[Warning], &[Warning]),
        (&[Message], &[Message, Message]),
        (&[], &[]),
    ];
    for (shown, expected) in cases {
        // Act
        let rows = ErrorListRows::new(snapshot(), true, |severity| shown.contains(&severity));

        // Assert
        let severities: Vec<Severity> = (0..10).filter_map(|position| rows.entry_at(position)).map(|listed| listed.entry.severity).collect();
        let positions: Vec<Option<usize>> = (0..rows.row_count()).map(|position| rows.position(rows.key_at(position)?)).collect();
        assert_eq!(severities, expected, "shown: {shown:?}");
        assert_eq!(positions, (0..expected.len()).map(Some).collect::<Vec<_>>(), "each row is found where it is, shown: {shown:?}");
    }
}

#[test]
fn shown_count_when_a_severity_is_hidden_should_be_0_and_its_entries_have_no_row() {
    // Arrange
    let all = snapshot();
    let error = all.entries().first().map(|listed| listed.id).expect("there are entries");

    // Act
    let rows = ErrorListRows::new(all, true, |severity| severity != Severity::Error);

    // Assert
    assert_eq!(
        [Severity::Error, Severity::Warning, Severity::Message].map(|severity| (rows.shows(severity), rows.shown_count(severity))),
        [(false, 0), (true, 1), (true, 2)]
    );
    assert_eq!((rows.position(ErrorRowKey::Entry(error)), rows.position(ErrorRowKey::Entry(ErrorListEntryId::new(99)))), (None, None));
    assert!(rows.snapshot().entry(error).is_some(), "it is hidden, not gone");
}
