//! The [`ValueList`] and [`ValueRow`] types.

use rustide_heap_snapshot::{FieldKind, FieldLayout, FieldValue, ObjectNumber, ObjectShape, ObjectValues};
use rustide_workspace::{KeptHeap, shown_program_name};

use crate::content_findings::quoted_text;

/// What stands before the number of a row in the name by which the commands know it.
const ROW_PREFIX: &str = "value-";

/// The values of an object that stand above what it refers to (MEMPROF-081): the simple fields of an object, or the simple elements of an array. A string that
/// a field refers to counts as simple, and so does a reference to nothing, which is in no table. All of them can be secrets of the program (MEMPROF-144).
#[derive(Debug)]
pub(crate) struct ValueList<'heap> {
    /// The heap that the object is in.
    heap: &'heap KeptHeap,
    /// The values.
    values: ObjectValues<'heap>,
}

/// A field or an element as a person reads it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ValueRow {
    /// The name of the field, or the place of the element, such as `[3]` or `[3].Key`.
    pub(crate) name: String,
    /// The value in one line. A long text is cut.
    pub(crate) shown: String,
}

impl<'heap> ValueList<'heap> {
    /// Returns the values of `object` in `heap`, or `None` when the snapshot has none.
    pub(crate) fn new(heap: &'heap KeptHeap, object: ObjectNumber) -> Option<Self> {
        Some(Self { heap, values: heap.values_of(object)? })
    }

    /// Returns how many characters the object has when it is a string, counted in units of UTF-16.
    pub(crate) fn text_length(&self) -> Option<u64> {
        (self.values.shape() == ObjectShape::Text).then(|| self.values.element_count())
    }

    /// Returns the first `count` characters of a string, or nothing for another object.
    pub(crate) fn text(&self, count: u64) -> String {
        self.values.text(0..count).unwrap_or_default()
    }

    /// Returns how many rows there are.
    pub(crate) fn row_count(&self) -> usize {
        match self.values.shape() {
            ObjectShape::Plain => self.fields().count(),
            ObjectShape::Array => usize::try_from(self.values.element_count()).unwrap_or(usize::MAX).saturating_mul(self.simple_field_count()),
            ObjectShape::Text => 0,
        }
    }

    /// Returns the row at `place`.
    pub(crate) fn row(&self, place: usize) -> Option<ValueRow> {
        let (name, value) = self.value(place)?;
        let text = value_text(value);
        let shown = if let Some(address) = target_of(value) {
            self.heap.object_at(address).map_or(text, |object| quoted_text(self.heap, object))
        } else if matches!(value, FieldValue::Character(_)) {
            format!("'{}'", shown_program_name(&text))
        } else {
            text
        };
        Some(ValueRow { name, shown })
    }

    /// Returns what the row that commands call `row` puts on the clipboard: the value without marks around it, and a text as a whole.
    pub(crate) fn copied(&self, row: &str) -> Option<String> {
        let place = row.strip_prefix(ROW_PREFIX)?.parse().ok()?;
        let (_, value) = self.value(place)?;
        let Some(address) = target_of(value) else { return Some(value_text(value)) };
        self.heap.values_of(self.heap.object_at(address)?)?.text(0..u64::MAX)
    }

    /// Returns the name and the value of the row at `place`.
    fn value(&self, place: usize) -> Option<(String, FieldValue)> {
        if self.values.shape() == ObjectShape::Plain {
            return self.fields().nth(place).map(|(field, value)| (field.name.clone(), value));
        }
        let count = self.simple_field_count();
        let index = u64::try_from(place.checked_div(count)?).ok()?;
        let (field, value) = self.values.element(index).filter(|(field, _)| field.kind != FieldKind::Reference).nth(place.checked_rem(count)?)?;
        Some((if field.name.is_empty() { format!("[{index}]") } else { format!("[{index}].{}", field.name) }, value))
    }

    /// Returns the fields of a plain object that have a row.
    fn fields(&self) -> impl Iterator<Item = (&'heap FieldLayout, FieldValue)> {
        self.values.fields().filter(|(_, value)| target_of(*value).is_none_or(|address| self.is_string(address)))
    }

    /// Returns whether the object at `address` is a string.
    fn is_string(&self, address: u64) -> bool {
        self.heap.object_at(address).and_then(|object| self.heap.values_of(object)).is_some_and(|values| values.shape() == ObjectShape::Text)
    }

    /// Returns how many fields that are no references each element of an array has.
    fn simple_field_count(&self) -> usize {
        self.values.element(0).filter(|(field, _)| field.kind != FieldKind::Reference).count()
    }
}

/// Returns by what name the commands know the row at `place`.
pub(crate) fn row_name(place: usize) -> String {
    format!("{ROW_PREFIX}{place}")
}

/// Returns the address of the object that `value` refers to, if it does.
const fn target_of(value: FieldValue) -> Option<u64> {
    match value {
        FieldValue::Reference(address) if address != 0 => Some(address),
        FieldValue::Reference(_)
        | FieldValue::Unknown
        | FieldValue::Boolean(_)
        | FieldValue::Character(_)
        | FieldValue::Signed(_)
        | FieldValue::Unsigned(_)
        | FieldValue::Single(_)
        | FieldValue::Double(_) => None,
    }
}

/// Returns how `value` is written. The object that a reference leads to is not looked at.
fn value_text(value: FieldValue) -> String {
    match value {
        FieldValue::Unknown => "cannot be read".to_owned(),
        FieldValue::Reference(0) => "null".to_owned(),
        FieldValue::Reference(address) => format!("0x{address:X}"),
        FieldValue::Boolean(is_true) => is_true.to_string(),
        FieldValue::Character(unit) => String::from_utf16_lossy(&[unit]),
        FieldValue::Signed(number) => number.to_string(),
        FieldValue::Unsigned(number) => number.to_string(),
        FieldValue::Single(number) => number.to_string(),
        FieldValue::Double(number) => number.to_string(),
    }
}
