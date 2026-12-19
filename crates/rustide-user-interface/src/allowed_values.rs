//! The [`AllowedValues`] type.

use std::{error::Error, fmt};

use serde::{
    Deserializer, de,
    de::{DeserializeOwned, Visitor},
    forward_to_deserialize_any,
};
use serde_json::{Value, json};

/// What a setting allows (OPTIONS-083), found out from the type of its value, which is the one place that says so ([`crate::Setting`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AllowedValues {
    /// On or off.
    Boolean,
    /// A whole number within limits, which are allowed themselves.
    Number {
        /// The smallest number.
        minimum: i64,
        /// The largest number.
        maximum: i64,
    },
    /// One of these names.
    Choice(&'static [&'static str]),
    /// Anything else, which only the feature itself can check.
    Text,
}

impl AllowedValues {
    /// Returns what the type `T` allows. `default` is a value of it, and `accepts` says whether a value is one of it. The numbers that a type accepts are
    /// expected to have no gaps, so the limits are found by halving.
    pub(crate) fn of<T: DeserializeOwned>(default: &Value, accepts: &dyn Fn(&Value) -> bool) -> Self {
        let mut found = Self::Text;
        // A probe hands out no value, so this always fails and only tells what was asked for.
        if T::deserialize(Probe { found: &mut found }).is_ok() {
            return Self::Text;
        }
        match (found, default.as_i64()) {
            (Self::Number { minimum, maximum }, Some(inside)) => {
                Self::Number { minimum: last_accepted(inside, minimum, accepts), maximum: last_accepted(inside, maximum, accepts) }
            }
            (found, _) => found,
        }
    }

    /// Returns it as agents read it.
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Boolean => json!({ "kind": "boolean" }),
            Self::Number { minimum, maximum } => json!({ "kind": "number", "minimum": minimum, "maximum": maximum }),
            Self::Choice(values) => json!({ "kind": "choice", "values": values }),
            Self::Text => json!({ "kind": "text" }),
        }
    }
}

/// A deserializer without a value, which notes what a type asks it for.
#[derive(Debug)]
struct Probe<'found> {
    /// What the type asked for.
    found: &'found mut AllowedValues,
}

impl Probe<'_> {
    /// Notes that the type allows `allowed`.
    fn find<T>(self, allowed: AllowedValues) -> Result<T, NoValue> {
        *self.found = allowed;
        Err(NoValue)
    }
}

/// Makes each method `$method` of a probe note the limits of the numbers of type `$number`, as far as they fit an `i64`.
macro_rules! find_numbers {
    ($($method:ident: $number:ty),*) => {
        $(fn $method<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            let limit = |value: $number| i64::try_from(value).ok();
            let (minimum, maximum) = (limit(<$number>::MIN).unwrap_or(i64::MIN), limit(<$number>::MAX).unwrap_or(i64::MAX));
            self.find(AllowedValues::Number { minimum, maximum })
        })*
    };
}

impl<'de> Deserializer<'de> for Probe<'_> {
    type Error = NoValue;

    find_numbers! {
        deserialize_i8: i8, deserialize_i16: i16, deserialize_i32: i32, deserialize_i64: i64, deserialize_i128: i128,
        deserialize_u8: u8, deserialize_u16: u16, deserialize_u32: u32, deserialize_u64: u64, deserialize_u128: u128
    }

    forward_to_deserialize_any! {
        f32 f64 char str string bytes byte_buf option unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
        self.find(AllowedValues::Text)
    }

    fn deserialize_bool<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
        self.find(AllowedValues::Boolean)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _name: &'static str, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(self, _name: &'static str, variants: &'static [&'static str], _visitor: V) -> Result<V::Value, Self::Error> {
        self.find(AllowedValues::Choice(variants))
    }
}

/// Says that a probe has no value to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NoValue;

impl fmt::Display for NoValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("there is no value")
    }
}

impl Error for NoValue {}

impl de::Error for NoValue {
    fn custom<T: fmt::Display>(_message: T) -> Self {
        Self
    }
}

/// Returns the number closest to `limit` that `accepts` takes, seen from `inside`, which it takes.
fn last_accepted(inside: i64, limit: i64, accepts: &dyn Fn(&Value) -> bool) -> i64 {
    if accepts(&Value::from(limit)) {
        return limit;
    }
    let (mut accepted, mut refused) = (inside, limit);
    while accepted.abs_diff(refused) > 1 {
        let middle = i64::midpoint(accepted, refused);
        if accepts(&Value::from(middle)) {
            accepted = middle;
        } else {
            refused = middle;
        }
    }
    accepted
}

#[cfg(test)]
#[path = "../tests/unit/allowed_values.rs"]
mod tests;
