//! Reading optional fields that a message always writes.

use serde::{Deserialize, Deserializer};

/// Reads a field that a message writes as `null` when it has no value.
///
/// serde reads a left-out optional field as `None`. Reading the field through this function makes leaving it out an error.
pub(crate) fn deserialize_written_option<'input, Source, T>(source: Source) -> Result<Option<T>, Source::Error>
where
    Source: Deserializer<'input>,
    T: Deserialize<'input>,
{
    Option::deserialize(source)
}
