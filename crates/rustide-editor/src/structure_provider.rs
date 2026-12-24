//! The [`StructureProvider`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot};

use crate::{DeclaredName, NavigationOutline, StructureRegion, TextBlock};

/// The extension point that finds the structure of a text: its collapsible regions, for the outlining glyphs and the structure guides, its declarations, to
/// which a search can be limited, and its comments, in which the Task List looks for tasks. A language service contributes one for its languages. It runs on
/// a background thread over a snapshot, so it never slows typing (AGENTS.md rule 24).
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

    /// Returns the types and members of `snapshot` that the navigation bar shows and lists (DOCWELL-042, DOCWELL-046), or `None` when the provider knows
    /// none of this language, which shows no navigation bar. The outline is worked out on a background thread over the snapshot.
    fn navigation_outline(&self, _snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        None
    }

    /// Returns the lines of the comments of `snapshot` in the order of the text (TASKLIST-011), or `None` when the provider knows no comments of this
    /// language, so that its files have no tasks (TASKLIST-010). A line is what a comment says on one line of the text: without the marks that make it a
    /// comment, without the marks that only begin a further line of the same comment, and without the white space around it. A line that says nothing is
    /// left out. The provider may parse the whole text for this.
    fn comment_lines(&self, _snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        None
    }

    /// Returns whether [`Self::pause_places`] can know any, so that the margin of the language's files offers breakpoints. It is asked at every drawing.
    fn knows_pause_places(&self) -> bool {
        false
    }

    /// Returns the places of `snapshot` at which a program can pause, ordered by where they begin, none of them empty and no two beginning at the same
    /// offset, or `None` when the provider knows none of this language, so that its files get no breakpoints (BREAKPOINT-016). Of a statement that holds
    /// others the place is its head alone. The provider may parse the whole text for this: it is asked on a background thread when the user sets a
    /// breakpoint, never while the user types.
    fn pause_places(&self, _snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        None
    }
}
