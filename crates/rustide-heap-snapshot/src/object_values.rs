//! The [`ObjectValues`] and [`FieldValue`] types.

use std::{fmt, ops::Range};

use crate::{AddressWidth, FieldKind, FieldLayout, ObjectShape, TypeLayout, numbers::to_count};

/// How many bytes a character of a string has.
const CHARACTER_LENGTH: u64 = 2;

/// The values of one object at the moment of the snapshot (MEMPROF-084). Every place is checked against the bytes that are there (MEMPROF-124), so an object
/// that says it has a billion elements has as many as its bytes.
#[derive(Clone, Copy)]
pub struct ObjectValues<'contents> {
    /// The bytes of the object behind the address of its type.
    bytes: &'contents [u8],
    /// What they mean.
    layout: &'contents TypeLayout,
    /// How long an address is.
    address_width: AddressWidth,
}

/// The value of a field or an element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldValue {
    /// It cannot be read.
    Unknown,
    /// The address of an object, or 0 for none.
    Reference(u64),
    /// Yes or no.
    Boolean(bool),
    /// A character of UTF-16.
    Character(u16),
    /// A whole number with a sign.
    Signed(i64),
    /// A whole number without a sign.
    Unsigned(u64),
    /// A floating-point number of 32 bits.
    Single(f32),
    /// A floating-point number of 64 bits.
    Double(f64),
}

impl<'contents> ObjectValues<'contents> {
    /// Creates the values of an object with `bytes`, which mean what `layout` says.
    pub const fn new(bytes: &'contents [u8], layout: &'contents TypeLayout, address_width: AddressWidth) -> Self {
        Self { bytes, layout, address_width }
    }

    /// Returns what the object is.
    pub const fn shape(&self) -> ObjectShape {
        self.layout.shape
    }

    /// Returns the fields of the object with their values. An array and a string have none; their elements are read by [`Self::element`] and [`Self::text`].
    pub fn fields(&self) -> impl Iterator<Item = (&'contents FieldLayout, FieldValue)> + use<'contents> {
        let fields = if self.layout.shape == ObjectShape::Plain { &*self.layout.fields } else { &[] };
        let values = *self;
        fields.iter().map(move |field| (field, values.value_at(u64::from(field.place), field.kind)))
    }

    /// Returns how many elements an array or characters a string has, counted in units of UTF-16. Other objects have none.
    pub fn element_count(&self) -> u64 {
        let element_length = match self.layout.shape {
            ObjectShape::Plain => return 0,
            ObjectShape::Text => CHARACTER_LENGTH,
            ObjectShape::Array => u64::from(self.layout.element_length),
        };
        let told = self.array_at::<4>(0).map_or(0, u32::from_le_bytes);
        let present = to_count(self.bytes.len()).saturating_sub(u64::from(self.layout.first));
        u64::from(told).min(present.checked_div(element_length).unwrap_or(0))
    }

    /// Returns the fields of the element `index` of an array with their values. An element that is no structure has one field without a name.
    pub fn element(&self, index: u64) -> impl Iterator<Item = (&'contents FieldLayout, FieldValue)> + use<'contents> {
        let is_there = self.layout.shape == ObjectShape::Array && index < self.element_count();
        let fields = if is_there { &*self.layout.fields } else { &[] };
        let start = u64::from(self.layout.first).saturating_add(index.saturating_mul(u64::from(self.layout.element_length)));
        let values = *self;
        fields.iter().map(move |field| (field, values.value_at(start.saturating_add(u64::from(field.place)), field.kind)))
    }

    /// Returns the characters of a string that are in `range`, as far as it has them, or `None` when the object is no string. Half a pair becomes the
    /// replacement character.
    pub fn text(&self, range: Range<u64>) -> Option<String> {
        Some(self.characters(range)?.collect())
    }

    /// Puts the whole text of a string into `buffer` in the place of what was there, and returns whether the object is a string. Reading many texts into one
    /// buffer asks for less memory than [`Self::text`] does.
    pub fn read_text(&self, buffer: &mut String) -> bool {
        buffer.clear();
        let Some(characters) = self.characters(0..u64::MAX) else { return false };
        buffer.extend(characters);
        true
    }

    /// Returns the characters of a string that are in `range`, as [`Self::text`] does.
    fn characters(&self, range: Range<u64>) -> Option<impl Iterator<Item = char> + use<'contents>> {
        let units = self.text_bytes()?.chunks_exact(2).skip(usize::try_from(range.start).unwrap_or(usize::MAX));
        let count = usize::try_from(range.end.saturating_sub(range.start)).unwrap_or(usize::MAX);
        let units = units.take(count).filter_map(|unit| unit.try_into().ok().map(u16::from_le_bytes));
        Some(char::decode_utf16(units).map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER)))
    }

    /// Returns the bytes of the characters of a string, or `None` when the object is no string.
    pub(crate) fn text_bytes(&self) -> Option<&'contents [u8]> {
        if self.layout.shape != ObjectShape::Text {
            return None;
        }
        let start = usize::try_from(self.layout.first).ok()?;
        let length = usize::try_from(self.element_count().saturating_mul(CHARACTER_LENGTH)).ok()?;
        self.bytes.get(start..start.checked_add(length)?)
    }

    /// Returns the bytes of the elements of an array and how many each has, or `None` when the object is no array or its elements take no room.
    pub(crate) fn element_bytes(&self) -> Option<(&'contents [u8], usize)> {
        if self.layout.shape != ObjectShape::Array || self.layout.element_length == 0 {
            return None;
        }
        let (start, length) = (usize::try_from(self.layout.first).ok()?, usize::try_from(self.layout.element_length).ok()?);
        let count = usize::try_from(self.element_count()).ok()?;
        Some((self.bytes.get(start..start.checked_add(count.checked_mul(length)?)?)?, length))
    }

    /// Returns the name of the first field through which the object refers to the one at `target`, or of the element of an array, such as `[3]` or `[3].Key`.
    /// It goes through all elements of an array, which can be millions.
    pub fn name_of_reference(&self, target: u64) -> Option<String> {
        let leads_there = |value: FieldValue| target != 0 && value == FieldValue::Reference(target);
        if let Some((field, _)) = self.fields().find(|(_, value)| leads_there(*value)) {
            return Some(field.name.clone());
        }
        if self.layout.shape != ObjectShape::Array || self.layout.fields.iter().all(|field| field.kind != FieldKind::Reference) {
            return None;
        }
        (0..self.element_count()).find_map(|index| {
            let (field, _) = self.element(index).find(|(_, value)| leads_there(*value))?;
            Some(if field.name.is_empty() { format!("[{index}]") } else { format!("[{index}].{}", field.name) })
        })
    }

    /// Returns the value of the kind `kind` at `place`.
    fn value_at(&self, place: u64, kind: FieldKind) -> FieldValue {
        self.known_value_at(place, kind).unwrap_or(FieldValue::Unknown)
    }

    /// Returns the value of the kind `kind` at `place`, or `None` when it cannot be read or is not there.
    fn known_value_at(&self, place: u64, kind: FieldKind) -> Option<FieldValue> {
        Some(match kind {
            FieldKind::Unknown => return None,
            FieldKind::Reference => FieldValue::Reference(self.address_at(place)?),
            FieldKind::Boolean => FieldValue::Boolean(self.array_at::<1>(place)? != [0]),
            FieldKind::Character => FieldValue::Character(u16::from_le_bytes(self.array_at(place)?)),
            FieldKind::Signed8 => FieldValue::Signed(i8::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Unsigned8 => FieldValue::Unsigned(u8::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Signed16 => FieldValue::Signed(i16::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Unsigned16 => FieldValue::Unsigned(u16::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Signed32 => FieldValue::Signed(i32::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Unsigned32 => FieldValue::Unsigned(u32::from_le_bytes(self.array_at(place)?).into()),
            FieldKind::Signed64 => FieldValue::Signed(i64::from_le_bytes(self.array_at(place)?)),
            FieldKind::Unsigned64 => FieldValue::Unsigned(u64::from_le_bytes(self.array_at(place)?)),
            FieldKind::Single => FieldValue::Single(f32::from_le_bytes(self.array_at(place)?)),
            FieldKind::Double => FieldValue::Double(f64::from_le_bytes(self.array_at(place)?)),
            FieldKind::SignedNative => FieldValue::Signed(match self.address_width {
                AddressWidth::Four => i32::from_le_bytes(self.array_at(place)?).into(),
                AddressWidth::Eight => i64::from_le_bytes(self.array_at(place)?),
            }),
            FieldKind::UnsignedNative => FieldValue::Unsigned(self.address_at(place)?),
        })
    }

    /// Returns the address at `place`.
    fn address_at(&self, place: u64) -> Option<u64> {
        Some(match self.address_width {
            AddressWidth::Four => u32::from_le_bytes(self.array_at(place)?).into(),
            AddressWidth::Eight => u64::from_le_bytes(self.array_at(place)?),
        })
    }

    /// Returns the `COUNT` bytes at `place`.
    fn array_at<const COUNT: usize>(&self, place: u64) -> Option<[u8; COUNT]> {
        self.bytes.get(usize::try_from(place).ok()?..)?.first_chunk().copied()
    }
}

impl fmt::Debug for ObjectValues<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The bytes can be a secret of the program.
        formatter.debug_struct("ObjectValues").field("shape", &self.layout.shape).field("byte_count", &self.bytes.len()).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/object_values.rs"]
mod tests;
