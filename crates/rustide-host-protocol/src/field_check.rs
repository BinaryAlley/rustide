//! What the checks of messages have in common: how long a text and how many entries a list may have.

use crate::ProtocolError;

/// Checks that `text`, the field `field`, has at most `limit` characters.
pub(crate) fn check_length(field: &str, text: &str, limit: usize) -> Result<(), ProtocolError> {
    // No text has more characters than bytes, so most texts need no counting.
    if text.len() > limit && text.chars().count() > limit {
        return Err(invalid(format!("the field `{field}` is longer than {limit} characters")));
    }
    Ok(())
}

/// Checks the length of `text` if there is one.
pub(crate) fn check_optional(field: &str, text: Option<&str>, limit: usize) -> Result<(), ProtocolError> {
    text.map_or(Ok(()), |text| check_length(field, text, limit))
}

/// Checks that `items` has at most `limit` entries.
pub(crate) fn check_count<Item>(field: &str, items: &[Item], limit: usize) -> Result<(), ProtocolError> {
    if items.len() > limit {
        return Err(invalid(format!("the field `{field}` holds {} entries, more than {limit}", items.len())));
    }
    Ok(())
}

/// Checks that something that must not be empty is not.
pub(crate) fn check_not_empty(field: &str, is_empty: bool) -> Result<(), ProtocolError> {
    if is_empty { Err(invalid(format!("the field `{field}` is empty"))) } else { Ok(()) }
}

/// Returns the error that says `reason`.
pub(crate) const fn invalid(reason: String) -> ProtocolError {
    ProtocolError::InvalidMessage { reason }
}

#[cfg(test)]
#[path = "../tests/unit/field_check.rs"]
mod tests;
