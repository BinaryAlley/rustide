//! The [`StructureProvider`] type.

use rustide_text::TextSnapshot;

use crate::{DeclaredName, StructureRegion, TextBlock};

/// The extension point that finds the structure of a text: its collapsible regions, for the outlining glyphs and the structure guides, and its declarations, to
/// which a search can be limited. A language service contributes one for its languages. It runs on a background thread over a snapshot, so it never slows
/// typing (AGENTS.md rule 24).
pub trait StructureProvider: Send + Sync {
    /// Returns the regions of `snapshot`, ordered by where they open.
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion>;

    /// Returns the declarations of `snapshot`, ordered by where they begin, and one before those inside it (QUICKFIND-038), or `None` when the provider knows
    /// none of this language. Its blocks are the paragraphs then.
    fn blocks(&self, _snapshot: &TextSnapshot) -> Option<Vec<TextBlock>> {
        None
    }

    /// Returns the types and members of `snapshot` above which the editor says how often they are used (REFHINT-001), ordered by where they begin. A provider
    /// that knows none leaves the default.
    fn declared_names(&self, _snapshot: &TextSnapshot) -> Vec<DeclaredName> {
        Vec::new()
    }
}
