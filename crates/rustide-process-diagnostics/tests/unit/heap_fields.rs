//! Unit tests for [`HeapFields`].

use crate::{HeapBlock, ToldRootKind, address_length::AddressLength, heap_event::HeapBlockKind, heap_fields::HeapFields};

/// The kinds of event that tell about the heap.
const ALL_KINDS: [HeapBlockKind; 7] = [
    HeapBlockKind::Types,
    HeapBlockKind::Roots,
    HeapBlockKind::WeakPairs,
    HeapBlockKind::Objects,
    HeapBlockKind::References,
    HeapBlockKind::Generation,
    HeapBlockKind::StaticFields,
];

/// Returns the fields of an event of the kind `kind` in a program of 32 bits, with one entry whose numbers are 0 and whose texts are empty.
fn event_with_one_entry(kind: HeapBlockKind) -> Vec<u8> {
    let counted = |entry_length: usize| [&[0; 4][..], &1_u32.to_le_bytes(), &[0; 2], &vec![0; entry_length]].concat();
    match kind {
        HeapBlockKind::Types => [&1_u32.to_le_bytes()[..], &[0; 2 + 31]].concat(),
        HeapBlockKind::StaticFields => [&1_u32.to_le_bytes()[..], &[0; 10 + 30]].concat(),
        HeapBlockKind::Generation => vec![0; 13],
        HeapBlockKind::Roots => counted(13),
        HeapBlockKind::WeakPairs => counted(12),
        HeapBlockKind::Objects => counted(28),
        HeapBlockKind::References => counted(8),
    }
}

/// Covers MEMPROF-116: an event that is cut off anywhere is not taken for a shorter one.
#[test]
fn block_when_the_event_is_cut_off_anywhere_should_be_unreadable() {
    for kind in ALL_KINDS {
        // Arrange
        let whole = event_with_one_entry(kind);

        // Act
        let first_whole = (0..=whole.len()).find(|length| HeapFields::new(&whole[..*length], AddressLength::Four).block(kind).is_ok());

        // Assert
        assert_eq!(first_whole, Some(whole.len()), "{kind:?}");
    }
}

/// Covers MEMPROF-110: a newer version of an event has its new fields behind those that it had before.
#[test]
fn block_when_a_newer_runtime_adds_fields_should_read_the_known_ones() {
    for kind in ALL_KINDS {
        // Arrange
        let known = event_with_one_entry(kind);
        let longer = [known.as_slice(), &[0xEE; 7]].concat();

        // Act
        let blocks = [known, longer].map(|event| HeapFields::new(&event, AddressLength::Four).block(kind));

        // Assert
        assert!(blocks[0].is_ok() && blocks[0] == blocks[1], "{kind:?}: {blocks:?}");
    }
}

/// Covers MEMPROF-058: a kind that nobody knows is still a root, and what it says about its place is no method.
#[test]
fn block_when_a_root_has_an_unknown_kind_should_be_something_else() {
    // Arrange
    let mut event = event_with_one_entry(HeapBlockKind::Roots);
    // Behind the head of 10 bytes and the address.
    event[14] = 200;
    event[19] = 1;

    // Act
    let block = HeapFields::new(&event, AddressLength::Four).block(HeapBlockKind::Roots);

    // Assert
    let Ok(HeapBlock::Roots(roots)) = block else { panic!("{block:?}") };
    assert_eq!(roots.iter().map(|root| (root.kind, root.method)).collect::<Vec<_>>(), [(ToldRootKind::Other, None)]);
}

#[test]
fn numbered_entries_when_the_kind_has_no_numbers_should_be_unreadable() {
    for kind in [HeapBlockKind::Types, HeapBlockKind::Generation, HeapBlockKind::StaticFields] {
        // Act
        let result = HeapFields::new(&[0; 100], AddressLength::Eight).numbered_entries(kind);

        // Assert
        assert!(result.is_err(), "{kind:?}");
    }
}
