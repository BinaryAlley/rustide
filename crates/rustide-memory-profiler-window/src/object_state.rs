//! The values of one object as state (MEMPROF-084, MEMPROF-144). All of it can be a secret of the program, so only who may read the memory of programs gets it.

use rustide_heap_snapshot::{FieldLayout, FieldValue, ObjectShape, ObjectValues};
use rustide_user_interface::StatePart;
use rustide_workspace::KeptHeap;
use serde_json::{Value, json};

use crate::{shown_object::ShownObject, type_text::TypeText};

/// How many characters of a string are told in the place of a reference to it, and are shown at first and more each time (MEMPROF-084).
pub(crate) const SHORT_TEXT_LENGTH: u64 = 1_000;

/// Returns `part` of the values of the object `shown`: of its fields, of the elements of an array, or of the characters of a string.
pub(crate) fn values_state(shown: &ShownObject, part: StatePart) -> Value {
    let (heap, object) = (shown.heap(), shown.object());
    let address = heap.address_of(object).map(address_text);
    let Some(values) = heap.values_of(object) else {
        return json!({ "address": address, "hasValues": false });
    };
    let start = u64::try_from(part.start()).unwrap_or(u64::MAX);
    let (kind, count, items) = match values.shape() {
        ObjectShape::Plain => {
            let fields = values.fields().skip(part.start()).map(|(field, value)| field_state(heap, field, value));
            ("fields", u64::try_from(values.fields().count()).unwrap_or(u64::MAX), part.read_items(fields))
        }
        ObjectShape::Array => {
            let elements = (start..values.element_count()).map(|index| element_state(heap, &values, index));
            ("elements", values.element_count(), part.read_items(elements))
        }
        ObjectShape::Text => {
            let end = start.saturating_add(u64::try_from(part.count()).unwrap_or(u64::MAX));
            let text = values.text(start..end).unwrap_or_default();
            ("text", values.element_count(), part.read_items([json!({ "text": text })]))
        }
    };
    let shown_characters = (values.shape() == ObjectShape::Text).then(|| shown.text_end().min(count));
    json!({ "address": address, "hasValues": true, "kind": kind, "first": start, "count": count, "values": items, "shownCharacters": shown_characters })
}

/// Returns the element `index` of the array with `values` as state. One that is a structure has fields.
fn element_state(heap: &KeptHeap, values: &ObjectValues<'_>, index: u64) -> Value {
    let fields: Vec<Value> = values.element(index).map(|(field, value)| field_state(heap, field, value)).collect();
    json!({ "element": index, "fields": fields })
}

/// Returns `field` with its `value` as state. Without a name it is an element that is no structure.
fn field_state(heap: &KeptHeap, field: &FieldLayout, value: FieldValue) -> Value {
    let (kind, told) = match value {
        FieldValue::Unknown => ("unknown", Value::Null),
        FieldValue::Reference(0) => ("reference", Value::Null),
        FieldValue::Reference(address) => ("reference", reference_state(heap, address)),
        FieldValue::Boolean(is_true) => ("boolean", is_true.into()),
        FieldValue::Character(unit) => ("character", String::from_utf16_lossy(&[unit]).into()),
        FieldValue::Signed(number) => ("number", number.into()),
        FieldValue::Unsigned(number) => ("number", number.into()),
        FieldValue::Single(number) => ("number", floating_state(number.is_finite(), number.to_string())),
        FieldValue::Double(number) => ("number", floating_state(number.is_finite(), number.to_string())),
    };
    json!({ "name": field.name, "kind": kind, "value": told })
}

/// Returns the floating-point number that is written as `text`: as a number when it `is_finite`, and otherwise as that text, because JSON has no such number.
fn floating_state(is_finite: bool, text: String) -> Value {
    let number = if is_finite { text.parse::<f64>().ok() } else { None };
    number.map_or_else(|| text.into(), Value::from)
}

/// Returns the object at `address` as state, with the beginning of its text when it is a string. A dump can have an address where no object begins.
fn reference_state(heap: &KeptHeap, address: u64) -> Value {
    let object = heap.object_at(address);
    let type_name = object.and_then(|known| heap.type_of(known)).map(|number| TypeText::of(heap, number).full_name);
    let text = object.and_then(|known| heap.values_of(known)).and_then(|values| values.text(0..SHORT_TEXT_LENGTH));
    json!({ "address": address_text(address), "type": type_name, "text": text })
}

/// Returns how `address` is written.
fn address_text(address: u64) -> String {
    format!("0x{address:X}")
}
