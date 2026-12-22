//! The [`OutputCategory`] type.

/// Where a piece of output that the debugger reports comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum OutputCategory {
    /// The debugger's own words about the session.
    #[serde(rename = "console")]
    Debugger,
    /// What the debugged program wrote to its standard output.
    #[serde(rename = "stdout")]
    StandardOutput,
    /// What the debugged program wrote to its standard error.
    #[serde(rename = "stderr")]
    StandardError,
}

#[cfg(test)]
#[path = "../tests/unit/output_category.rs"]
mod tests;
