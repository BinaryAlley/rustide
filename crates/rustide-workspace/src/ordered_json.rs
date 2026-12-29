//! The [`OrderedJson`] type.

use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;

/// A JSON value that keeps the fields of its objects in the order of the file, so that a file of another program can be written again without moving what
/// Rustide does not know (REFS-061).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum OrderedJson {
    /// An object, whose fields can have the same name.
    Object(Vec<(String, Self)>),
    /// A list.
    List(Vec<Self>),
    /// A text, a number, a truth value or nothing.
    Plain(Value),
}

impl OrderedJson {
    /// Returns the text `text` as a value.
    pub(crate) fn text(text: &str) -> Self {
        Self::Plain(Value::from(text))
    }

    /// Returns the first field called `name`, if this is an object that has it.
    pub(crate) fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(fields) => fields.iter().find(|(known, _)| known == name).map(|(_, value)| value),
            Self::List(_) | Self::Plain(_) => None,
        }
    }

    /// Gives the first field called `name` the value `value`, or adds it at the end, if this is an object.
    pub(crate) fn set_field(&mut self, name: &str, value: Self) {
        if let Self::Object(fields) = self {
            match fields.iter_mut().find(|(known, _)| known == name) {
                Some((_, present)) => *present = value,
                None => fields.push((name.to_owned(), value)),
            }
        }
    }

    /// Returns the first field called `name` to change it, if this is an object that has it.
    pub(crate) fn field_mut(&mut self, name: &str) -> Option<&mut Self> {
        match self {
            Self::Object(fields) => fields.iter_mut().find(|(known, _)| known == name).map(|(_, value)| value),
            Self::List(_) | Self::Plain(_) => None,
        }
    }

    /// Returns the text that this is, if it is one.
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Self::Plain(value) => value.as_str(),
            Self::Object(_) | Self::List(_) => None,
        }
    }

    /// Returns the values of the list that this is, if it is one.
    pub(crate) fn as_list(&self) -> Option<&[Self]> {
        match self {
            Self::List(values) => Some(values),
            Self::Object(_) | Self::Plain(_) => None,
        }
    }

    /// Returns the values of the list that this is, to change them, if it is one.
    pub(crate) const fn as_list_mut(&mut self) -> Option<&mut Vec<Self>> {
        match self {
            Self::List(values) => Some(values),
            Self::Object(_) | Self::Plain(_) => None,
        }
    }
}

impl Serialize for OrderedJson {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Object(fields) => serializer.collect_map(fields.iter().map(|(name, value)| (name, value))),
            Self::List(values) => serializer.collect_seq(values),
            Self::Plain(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for OrderedJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(OrderedJsonVisitor)
    }
}

/// Makes an [`OrderedJson`] of what a file holds.
struct OrderedJsonVisitor;

impl<'de> Visitor<'de> for OrderedJsonVisitor {
    type Value = OrderedJson;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<OrderedJson, E> {
        Ok(OrderedJson::Plain(value.into()))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<OrderedJson, E> {
        Ok(OrderedJson::Plain(value.into()))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<OrderedJson, E> {
        Ok(OrderedJson::Plain(value.into()))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<OrderedJson, E> {
        Ok(OrderedJson::Plain(value.into()))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<OrderedJson, E> {
        Ok(OrderedJson::text(value))
    }

    fn visit_unit<E: Error>(self) -> Result<OrderedJson, E> {
        Ok(OrderedJson::Plain(Value::Null))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<OrderedJson, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element()? {
            values.push(value);
        }
        Ok(OrderedJson::List(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<OrderedJson, A::Error> {
        let mut fields = Vec::new();
        while let Some(field) = map.next_entry()? {
            fields.push(field);
        }
        Ok(OrderedJson::Object(fields))
    }
}
