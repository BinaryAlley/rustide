//! What the debugger's words about the symbols of a module mean.

/// Returns whether a module has symbols of which the debugger says `status`; `None` when it says something else than whether they were found. The protocol
/// leaves the words to the debugger, so they are known here, beside the rest that is known of it.
pub fn has_symbols(status: &str) -> Option<bool> {
    match status {
        "Symbols loaded." => Some(true),
        "Symbols not found." => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_status.rs"]
mod tests;
