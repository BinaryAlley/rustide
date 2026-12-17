//! The [`StructureProvider`] type.

use rustide_text::TextSnapshot;

use crate::StructureRegion;

/// The extension point that finds a text's collapsible regions, for the outlining glyphs and the structure guides. A
/// language service contributes one for its languages. It runs on a background thread over a snapshot, so it never
/// slows typing (AGENTS.md rule 24).
pub trait StructureProvider: Send + Sync {
    /// Returns the regions of `snapshot`, ordered by where they open.
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion>;
}
