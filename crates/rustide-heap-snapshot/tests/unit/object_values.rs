//! Unit tests for [`ObjectValues`].

use proptest::{collection::vec, prelude::*};

use crate::{AddressWidth, FieldKind, FieldLayout, FieldValue, ObjectShape, ObjectValues, TypeLayout, fixtures::text_bytes};

/// Returns the field `name` of the kind `kind` at `place`.
fn field(place: u32, kind: FieldKind, name: &str) -> FieldLayout {
    FieldLayout { place, kind, name: name.to_owned() }
}

/// Returns the layout of an array whose elements have `fields`.
fn array_of(element_length: u32, fields: Vec<FieldLayout>) -> TypeLayout {
    TypeLayout { shape: ObjectShape::Array, first: 8, element_length, fields }
}

/// Returns the layout of a string.
fn text_layout() -> TypeLayout {
    TypeLayout { shape: ObjectShape::Text, first: 4, element_length: 2, fields: Vec::new() }
}

/// Covers MEMPROF-084.
#[test]
fn fields_when_called_should_read_each_kind() {
    // Arrange
    let cases: [(FieldKind, Vec<u8>, FieldValue); 16] = [
        (FieldKind::Unknown, vec![1; 8], FieldValue::Unknown),
        (FieldKind::Reference, 0x1_0000_0000_u64.to_le_bytes().to_vec(), FieldValue::Reference(1 << 32)),
        (FieldKind::Boolean, vec![1], FieldValue::Boolean(true)),
        (FieldKind::Character, vec![0x41, 0], FieldValue::Character(0x41)),
        (FieldKind::Signed8, vec![0xFF], FieldValue::Signed(-1)),
        (FieldKind::Unsigned8, vec![0xFF], FieldValue::Unsigned(255)),
        (FieldKind::Signed16, vec![0xFE, 0xFF], FieldValue::Signed(-2)),
        (FieldKind::Unsigned16, vec![0xFE, 0xFF], FieldValue::Unsigned(65_534)),
        (FieldKind::Signed32, (-3_i32).to_le_bytes().to_vec(), FieldValue::Signed(-3)),
        (FieldKind::Unsigned32, u32::MAX.to_le_bytes().to_vec(), FieldValue::Unsigned(u32::MAX.into())),
        (FieldKind::Signed64, i64::MIN.to_le_bytes().to_vec(), FieldValue::Signed(i64::MIN)),
        (FieldKind::Unsigned64, u64::MAX.to_le_bytes().to_vec(), FieldValue::Unsigned(u64::MAX)),
        (FieldKind::Single, 1.5_f32.to_le_bytes().to_vec(), FieldValue::Single(1.5)),
        (FieldKind::Double, (-2.5_f64).to_le_bytes().to_vec(), FieldValue::Double(-2.5)),
        (FieldKind::SignedNative, (-4_i64).to_le_bytes().to_vec(), FieldValue::Signed(-4)),
        (FieldKind::UnsignedNative, 7_u64.to_le_bytes().to_vec(), FieldValue::Unsigned(7)),
    ];
    for (kind, bytes, expected) in cases {
        let layout = TypeLayout { fields: vec![field(0, kind, "Value")], ..TypeLayout::default() };

        // Act
        let read: Vec<FieldValue> = ObjectValues::new(&bytes, &layout, AddressWidth::Eight).fields().map(|(_, value)| value).collect();

        // Assert
        assert_eq!(read, [expected], "{kind:?}");
    }
}

/// Covers MEMPROF-062: many texts are read into one buffer, which has only the last one, and nothing after an object that is no string.
#[test]
fn read_text_when_the_buffer_has_another_text_should_replace_it() {
    // Arrange
    let (bytes, layout) = (text_bytes("no"), text_layout());
    let mut buffer = "another text".to_owned();

    // Act
    let is_text = ObjectValues::new(&bytes, &layout, AddressWidth::Eight).read_text(&mut buffer);
    let read = buffer.clone();
    let is_plain_text = ObjectValues::new(&bytes, &TypeLayout::default(), AddressWidth::Eight).read_text(&mut buffer);

    // Assert
    assert_eq!((is_text, read.as_str(), is_plain_text, buffer.as_str()), (true, "no", false, ""));
}

/// Covers MEMPROF-104: in a program of 32 bits, addresses have four bytes.
#[test]
fn fields_when_addresses_have_four_bytes_should_read_no_more() {
    // Arrange
    let bytes = [0xFF; 8];
    let kinds = [FieldKind::Reference, FieldKind::SignedNative, FieldKind::UnsignedNative];
    let layout = TypeLayout { fields: kinds.map(|kind| field(0, kind, "Value")).to_vec(), ..TypeLayout::default() };

    // Act
    let read: Vec<FieldValue> = ObjectValues::new(&bytes, &layout, AddressWidth::Four).fields().map(|(_, value)| value).collect();

    // Assert
    assert_eq!(read, [FieldValue::Reference(u32::MAX.into()), FieldValue::Signed(-1), FieldValue::Unsigned(u32::MAX.into())]);
}

/// Covers MEMPROF-124: a field behind the end of the object has no value.
#[test]
fn fields_when_the_place_is_outside_should_return_unknown() {
    // Arrange
    let fields = vec![field(5, FieldKind::Unsigned32, "Partly"), field(u32::MAX, FieldKind::Unsigned8, "Far")];
    let layout = TypeLayout { fields, ..TypeLayout::default() };

    // Act
    let read: Vec<FieldValue> = ObjectValues::new(&[1; 8], &layout, AddressWidth::Eight).fields().map(|(_, value)| value).collect();

    // Assert
    assert_eq!(read, [FieldValue::Unknown; 2]);
}

/// Covers MEMPROF-084.
#[test]
fn text_when_the_object_is_a_string_should_return_the_wanted_part() {
    // Arrange
    let (bytes, layout) = (text_bytes("a😀bc"), text_layout());
    let values = ObjectValues::new(&bytes, &layout, AddressWidth::Eight);

    // Act
    let texts = [values.text(0..100), values.text(3..4), values.text(0..2), values.text(9..12)];

    // Assert
    assert_eq!(texts, ["a😀bc", "b", "a\u{FFFD}", ""].map(|text| Some(text.to_owned())));
    assert_eq!(values.element_count(), 5);
}

/// Covers MEMPROF-084.
#[test]
fn text_when_the_object_is_no_string_should_return_none() {
    // Arrange
    let (bytes, layout) = (text_bytes("abc"), TypeLayout::default());

    // Act
    let text = ObjectValues::new(&bytes, &layout, AddressWidth::Eight).text(0..3);

    // Assert
    assert_eq!(text, None);
}

/// Covers MEMPROF-124: an array that says it has a billion elements has those that are in its bytes.
#[test]
fn element_count_when_the_object_claims_too_many_should_return_how_many_are_there() {
    // Arrange
    let mut bytes = 1_000_000_000_u32.to_le_bytes().to_vec();
    bytes.resize(8 + 12, 0);
    let (numbers, texts, broken) = (array_of(4, Vec::new()), text_layout(), array_of(0, Vec::new()));

    // Act
    let counts = [&numbers, &texts, &broken].map(|layout| ObjectValues::new(&bytes, layout, AddressWidth::Eight).element_count());

    // Assert
    assert_eq!(counts, [3, 8, 0]);
}

/// Covers MEMPROF-084.
#[test]
fn element_when_elements_are_structures_should_return_the_fields_of_that_element() {
    // Arrange
    let layout = array_of(4, vec![field(0, FieldKind::Unsigned16, "X"), field(2, FieldKind::Unsigned16, "Y")]);
    let bytes = [2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0];
    let values = ObjectValues::new(&bytes, &layout, AddressWidth::Eight);

    // Act
    let elements: Vec<Vec<(String, FieldValue)>> =
        (0..3).map(|index| values.element(index).map(|(field, value)| (field.name.clone(), value)).collect()).collect();

    // Assert
    let expected = |first, second| vec![("X".to_owned(), FieldValue::Unsigned(first)), ("Y".to_owned(), FieldValue::Unsigned(second))];
    assert_eq!(elements, [expected(1, 2), expected(3, 4), Vec::new()]);
    assert_eq!(values.fields().count(), 0);
}

/// Covers MEMPROF-084: a reference has the name of its field.
#[test]
fn name_of_reference_when_an_object_refers_to_another_should_return_the_field_or_the_place() {
    // Arrange
    let object = TypeLayout { fields: vec![field(0, FieldKind::Unsigned64, "Number"), field(8, FieldKind::Reference, "Next")], ..TypeLayout::default() };
    let array = array_of(8, vec![field(0, FieldKind::Reference, "")]);
    let structures = array_of(8, vec![field(0, FieldKind::Reference, "Key")]);
    let bytes = [2_u64.to_le_bytes(), 0x50_u64.to_le_bytes(), 0x60_u64.to_le_bytes()].concat();
    let name = |layout: &TypeLayout, target| ObjectValues::new(&bytes, layout, AddressWidth::Eight).name_of_reference(target);

    // Act
    let names = [name(&object, 0x50), name(&array, 0x60), name(&structures, 0x50), name(&object, 2), name(&array, 0x70), name(&array, 0)];

    // Assert
    assert_eq!(names, [Some("Next"), Some("[1]"), Some("[0].Key"), None, None, None].map(|expected| expected.map(str::to_owned)));
}

proptest! {
    /// Covers MEMPROF-124: nothing in the bytes or the layout makes reading fail.
    #[test]
    fn element_when_bytes_and_layout_are_anything_should_never_panic(
        bytes in vec(any::<u8>(), 0..64),
        (shape, first, element_length) in (0_u32..3, any::<u32>(), any::<u32>()),
        fields in vec((any::<u32>(), 0_u32..16), 0..4),
        (index, target) in (any::<u64>(), any::<u64>()),
    ) {
        // Arrange
        let fields = fields.into_iter().filter_map(|(place, kind)| Some(field(place, FieldKind::from_number(kind)?, "F"))).collect();
        for (start, length) in [(first, element_length), (first % 70, element_length % 9)] {
            let shape = ObjectShape::from_number(shape).expect("there are three shapes");
            let layout = TypeLayout { shape, first: start, element_length: length, fields: Clone::clone(&fields) };
            let values = ObjectValues::new(&bytes, &layout, AddressWidth::Eight);

            // Act
            let read = values.fields().count() + values.element(index).count() + values.element(0).count();
            let (text, _) = (values.text(0..index), values.name_of_reference(target));

            // Assert
            prop_assert!(read <= 3 * layout.fields.len());
            prop_assert!(text.is_none_or(|text| text.chars().count() <= bytes.len()));
        }
    }
}
