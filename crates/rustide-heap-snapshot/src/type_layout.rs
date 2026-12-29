//! The [`TypeLayout`], [`FieldLayout`], [`FieldKind`] and [`ObjectShape`] types.

/// Where the values of the objects of a type are in their bytes (MEMPROF-084). The bytes of an object begin behind the address of its type.
///
/// The default is the layout of a type of which nothing is known. A layout can say anything: whoever reads with it checks every place against the bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeLayout {
    /// What the objects are.
    pub shape: ObjectShape,
    /// Where the first element of an array or the first character of a string is.
    pub first: u32,
    /// How many bytes an element or a character has. 0 for other objects.
    pub element_length: u32,
    /// The fields of an object, or of one element of an array.
    pub fields: Vec<FieldLayout>,
}

/// A field of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldLayout {
    /// Where its value is, from the beginning of the bytes of the object or of the element.
    pub place: u32,
    /// What its value is.
    pub kind: FieldKind,
    /// Its name, which the program chose. A field of a structure in a field has both names, such as `position.X`. The elements of an array that are no
    /// structures have none.
    pub name: String,
}

/// What the objects of a type are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ObjectShape {
    /// Objects with fields.
    #[default]
    Plain,
    /// Strings. They begin with how many characters they have.
    Text,
    /// Arrays. They begin with how many elements they have.
    Array,
}

/// What the value of a field is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldKind {
    /// Something that Rustide cannot read.
    Unknown,
    /// The address of an object, or 0 for none.
    Reference,
    /// Yes or no.
    Boolean,
    /// A character of UTF-16.
    Character,
    /// A number of 8 bits with a sign.
    Signed8,
    /// A number of 8 bits.
    Unsigned8,
    /// A number of 16 bits with a sign.
    Signed16,
    /// A number of 16 bits.
    Unsigned16,
    /// A number of 32 bits with a sign.
    Signed32,
    /// A number of 32 bits.
    Unsigned32,
    /// A number of 64 bits with a sign.
    Signed64,
    /// A number of 64 bits.
    Unsigned64,
    /// A floating-point number of 32 bits.
    Single,
    /// A floating-point number of 64 bits.
    Double,
    /// A number with a sign that is as long as an address.
    SignedNative,
    /// A number that is as long as an address, or an address of something that is no object.
    UnsignedNative,
}

impl ObjectShape {
    /// Every shape, by the number that stands for it in files and in what the language host tells.
    pub const ALL: [Self; 3] = [Self::Plain, Self::Text, Self::Array];

    /// Returns the shape for which `number` stands.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }

    /// Returns the number that stands for it.
    pub const fn number(self) -> u32 {
        match self {
            Self::Plain => 0,
            Self::Text => 1,
            Self::Array => 2,
        }
    }
}

impl FieldKind {
    /// Every kind, by the number that stands for it in files and in what the language host tells.
    pub const ALL: [Self; 16] = [
        Self::Unknown,
        Self::Reference,
        Self::Boolean,
        Self::Character,
        Self::Signed8,
        Self::Unsigned8,
        Self::Signed16,
        Self::Unsigned16,
        Self::Signed32,
        Self::Unsigned32,
        Self::Signed64,
        Self::Unsigned64,
        Self::Single,
        Self::Double,
        Self::SignedNative,
        Self::UnsignedNative,
    ];

    /// Returns the kind for which `number` stands.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }

    /// Returns the number that stands for it.
    pub const fn number(self) -> u32 {
        match self {
            Self::Unknown => 0,
            Self::Reference => 1,
            Self::Boolean => 2,
            Self::Character => 3,
            Self::Signed8 => 4,
            Self::Unsigned8 => 5,
            Self::Signed16 => 6,
            Self::Unsigned16 => 7,
            Self::Signed32 => 8,
            Self::Unsigned32 => 9,
            Self::Signed64 => 10,
            Self::Unsigned64 => 11,
            Self::Single => 12,
            Self::Double => 13,
            Self::SignedNative => 14,
            Self::UnsignedNative => 15,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/type_layout.rs"]
mod tests;
