//! The [`ReferenceHint`] type.

use std::sync::Arc;

use rustide_language::{CallingMethod, ReferenceCount};
use rustide_text::LineIndex;

use crate::DeclaredName;

/// The small line above a declaration that says how often it is used (REFHINT-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceHint {
    /// The declaration, in the current text.
    pub declaration: DeclaredName,
    /// The line where the declaration begins, above which the hint stands.
    pub line: LineIndex,
    /// How often it was used when that was counted last, or `None` while that is not known.
    pub count: Option<ReferenceCount>,
    /// The state of the code, by a number that whoever counts gives it, in which it was counted last, or in which counting failed; `None` before the first
    /// time.
    pub counted_at: Option<u64>,
    /// The methods that used it when they were looked for last, in the projects that were of interest then (REFHINT-033).
    pub callers: Arc<[CallingMethod]>,
    /// The state of the code and the projects, by a number that whoever looks for them gives it, in which they were looked for last, or in which that failed;
    /// `None` before the first time.
    pub callers_found_at: Option<u64>,
}

impl ReferenceHint {
    /// Returns whether it is known that something uses the declaration, so that there are references to list (REFHINT-006).
    pub fn has_references(&self) -> bool {
        self.count.is_some_and(|known| known.count > 0 || known.has_more)
    }

    /// Returns what the hint says (REFHINT-002).
    pub fn text(&self) -> String {
        match self.count {
            None => "- references".to_owned(),
            Some(ReferenceCount { count, has_more: true }) => format!("{count}+ references"),
            Some(ReferenceCount { count: 1, has_more: false }) => "1 reference".to_owned(),
            Some(ReferenceCount { count, has_more: false }) => format!("{count} references"),
        }
    }
}
