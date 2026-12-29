//! Unit tests for [`SurvivalRecord`].

use crate::{
    ObjectAddress, SurvivedStretch,
    address_length::AddressLength,
    survival_record::{SurvivalRecord, SurvivalRecordKind},
    trace_end::TraceEnd,
};

/// Every kind of event about survivors.
const ALL_KINDS: [SurvivalRecordKind; 6] = [
    SurvivalRecordKind::Started,
    SurvivalRecordKind::Ended,
    SurvivalRecordKind::Staying,
    SurvivalRecordKind::Moved,
    SurvivalRecordKind::Generation,
    SurvivalRecordKind::Summary,
];

/// Returns the fields of a block with the number 3 of `count` stretches, each with `numbers` as numbers of `address_length` bytes and the length 48.
fn block(count: u32, numbers: &[u64], address_length: AddressLength) -> Vec<u8> {
    let entry: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes().into_iter().take(address_length.bytes())).chain(48_u64.to_le_bytes()).collect();
    let mut fields = [3_u32, count].into_iter().flat_map(u32::to_le_bytes).chain([9, 0]).collect::<Vec<u8>>();
    for _ in 0..count {
        fields.extend(&entry);
    }
    fields
}

/// Covers MEMPROF-044: stretches that stayed have one address and those that moved two, each as long as an address of the program.
#[test]
fn read_when_stretches_have_survived_should_give_where_they_were_and_are() {
    let address = ObjectAddress::new;
    for address_length in [AddressLength::Four, AddressLength::Eight] {
        for (kind, numbers, to) in [(SurvivalRecordKind::Staying, &[0x1000][..], 0x1000), (SurvivalRecordKind::Moved, &[0x1000, 0x800], 0x800)] {
            // Act
            let record = SurvivalRecord::read(kind, &block(2, numbers, address_length), address_length);

            // Assert
            let stretch = SurvivedStretch { from: address(0x1000), to: address(to), length: 48 };
            let expected = SurvivalRecord::Survivors { index: 3, is_moved: kind == SurvivalRecordKind::Moved, is_full: false, stretches: vec![stretch; 2] };
            assert_eq!(record, Ok(expected), "{kind:?}, {address_length:?}");
        }
    }
}

/// Covers MEMPROF-044: a block with as much as the runtime puts into one was sent before the end, which is when it can lose the other kind.
#[test]
fn read_when_a_block_has_no_room_for_more_should_be_full() {
    for (kind, numbers, capacity) in [(SurvivalRecordKind::Staying, &[0x1000][..], 64_256 / 16), (SurvivalRecordKind::Moved, &[0x1000, 0x800], 64_256 / 24)] {
        for (count, expected) in [(capacity, true), (capacity / 2, false)] {
            // Act
            let record = SurvivalRecord::read(kind, &block(count, numbers, AddressLength::Eight), AddressLength::Eight);

            // Assert
            assert!(matches!(record, Ok(SurvivalRecord::Survivors { is_full, .. }) if is_full == expected), "{kind:?} with {count}");
        }
    }
}

/// Covers MEMPROF-044 and MEMPROF-124: nothing is read from an event that is shorter than it says, also when it says that it has very much.
#[test]
fn read_when_the_event_is_cut_off_should_be_unreadable() {
    for kind in ALL_KINDS {
        let mut much = block(0, &[], AddressLength::Eight);
        much[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        let is_block = matches!(kind, SurvivalRecordKind::Staying | SurvivalRecordKind::Moved);
        for payload in [&[][..], &[1, 0, 0, 0], &much].into_iter().filter(|payload| is_block || payload.len() < 5) {
            // Act
            let record = SurvivalRecord::read(kind, payload, AddressLength::Eight);

            // Assert
            assert!(matches!(record, Err(TraceEnd::Unreadable(_))), "{kind:?}: {record:?}");
        }
    }
}
