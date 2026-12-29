//! The [`StructureProvider`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot};

use crate::{ArgumentPlace, DeclaredName, NamedValue, NavigationOutline, StructureRegion, TextBlock};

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

    /// Returns the value that the name at `position` of `snapshot` stands for while a program is paused at the statement that begins at `statement`, or `None`
    /// when nothing there names one, or when it is not certain that it is one of the function that the program is in (VARIABLES-101, VARIABLES-102). The
    /// provider goes by the meaning of the code as far as the syntax tells it, and never by the letters alone. It may parse the whole text for this: it is
    /// asked on a background thread, once each time the pointer has rested on a name during a pause.
    fn named_value(&self, _snapshot: &TextSnapshot, _position: ByteOffset, _statement: ByteOffset) -> Option<NamedValue> {
        None
    }

    /// Returns where the expression is that ends with the name at `position` of `snapshot`, with all that stands before it, such as `basket.Get(1).Label` on
    /// `Label`, or `None` when no name of a value is there, or when the provider knows none of this language (VARIABLES-134). It may parse the whole text for
    /// this: it is asked on a background thread, when the user wants to watch what is at the caret.
    fn expression_at(&self, _snapshot: &TextSnapshot, _position: ByteOffset) -> Option<Range<ByteOffset>> {
        None
    }

    /// Returns which argument `caret` stands in of the call whose bracket opens at `open` in `snapshot`, or `None` when the caret is not between its brackets,
    /// when no bracket opens there, or when the provider knows none of this language (PARAMINFO-007). A block of statements between the brackets is not inside
    /// of the call. This is asked on the user interface thread, for each key and each movement of the caret while the box about the parameters is open, so the
    /// provider reads no more than the brackets, and gives up on a call that is longer than any that a person writes.
    fn argument_place(&self, _snapshot: &TextSnapshot, _open: ByteOffset, _caret: ByteOffset) -> Option<ArgumentPlace> {
        None
    }
}
