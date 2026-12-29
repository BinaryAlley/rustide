//! Unit tests for [`read_layouts`].

use rustide_heap_snapshot::{FieldKind, FieldLayout, ObjectShape, TypeLayout};
use rustide_process_diagnostics::RuntimeTypeId;

use super::read_layouts;
use crate::{HeapType, SnapshotDumpError};

/// Returns the types with the numbers 7 and 9 for the runtime.
fn types() -> [HeapType; 2] {
    [7, 9].map(|number| HeapType { id: RuntimeTypeId::new(number), name: None, is_array: false, is_delegate: false, has_finalizer: false })
}

/// Returns what the host writes for the type `id` with the shape `shape` and `fields`, each with its kind and name.
fn told(id: u64, shape: u8, fields: &[(u8, &[u8])]) -> Vec<u8> {
    let count = u32::try_from(fields.len()).expect("there are few");
    let mut bytes = [&id.to_le_bytes()[..], &[shape], &4_u32.to_le_bytes(), &2_u32.to_le_bytes(), &count.to_le_bytes()].concat();
    for (kind, name) in fields {
        let length = u16::try_from(name.len()).expect("it is short");
        bytes.extend([&16_u32.to_le_bytes()[..], &[*kind], &length.to_le_bytes(), name].concat());
    }
    bytes
}

/// Covers MEMPROF-084 and MEMPROF-113.
#[test]
fn read_layouts_when_types_are_told_should_give_each_its_own() {
    // Arrange
    let bytes = [told(9, 0, &[(1, b"Next"), (8, b"Count")]), told(1, 2, &[]), told(7, 1, &[])].concat();

    // Act
    let layouts = read_layouts(&bytes, &types());

    // Assert
    let field = |kind, name: &str| FieldLayout { place: 16, kind, name: name.to_owned() };
    let expected = [
        TypeLayout { shape: ObjectShape::Text, first: 4, element_length: 2, fields: Vec::new() },
        TypeLayout {
            shape: ObjectShape::Plain,
            first: 4,
            element_length: 2,
            fields: vec![field(FieldKind::Reference, "Next"), field(FieldKind::Signed32, "Count")],
        },
    ];
    assert_eq!(layouts, Ok(expected.to_vec()));
}

/// Covers MEMPROF-124: a type of which nothing was told has no fields.
#[test]
fn read_layouts_when_nothing_is_told_should_give_empty_layouts() {
    // Act
    let layouts = read_layouts(&[], &types());

    // Assert
    assert_eq!(layouts, Ok(vec![TypeLayout::default(); 2]));
}

/// Covers MEMPROF-148: the name of a field is chosen by the program.
#[test]
fn read_layouts_when_a_name_has_a_line_break_should_replace_it() {
    // Act
    let layouts = read_layouts(&told(7, 0, &[(1, b"a\nb")]), &types()).expect("the file makes sense");

    // Assert
    assert_eq!(layouts[0].fields[0].name, "a\u{FFFD}b");
}

/// Covers MEMPROF-124.
#[test]
fn read_layouts_when_the_file_makes_no_sense_should_refuse_it() {
    // Arrange
    let whole = told(7, 0, &[(1, b"Next")]);
    let mut many = told(7, 0, &[]);
    let count = many.len() - 4;
    many[count..].copy_from_slice(&u32::MAX.to_le_bytes());
    let cut = (1..whole.len()).map(|length| whole[..length].to_vec());
    let cases = [many, told(7, 3, &[]), told(7, 0, &[(16, b"Next")]), told(7, 0, &[(1, &[0xFF])])];
    for bytes in cut.chain(cases) {
        // Act
        let result = read_layouts(&bytes, &types());

        // Assert
        assert_eq!(result, Err(SnapshotDumpError::Contradiction.into()), "{bytes:?}");
    }
}
