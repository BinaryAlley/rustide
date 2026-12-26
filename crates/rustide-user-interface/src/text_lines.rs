//! The [`TextLines`] trait.

use rustide_workspace::OutputSnapshot;

/// The lines of a text that is read from the top and grows at its end, such as an output of the Output window. [`crate::OutputReading`] and
/// [`crate::TextGeometry`] work with any such text, so that the caret, the selection and scrolling are the same in each of them.
pub trait TextLines {
    /// Returns the number of lines.
    fn line_count(&self) -> usize;

    /// Returns the text of the line at `index`, counted from 0 at the top, or `None` past the last one.
    fn line_text(&self, index: usize) -> Option<&str>;

    /// Returns the number of the line at `index`. It stays the same while older lines are removed, until the text is emptied.
    fn number_of(&self, index: usize) -> u64;

    /// Returns the index of the line with the number `number`, or `None` when it was removed or is still to come.
    fn index_of(&self, number: u64) -> Option<usize>;

    /// Returns how often the text was emptied before these lines. The numbers of lines with the same count belong together.
    fn emptied_count(&self) -> u64;

    /// Returns how many columns the widest line spans. This is asked for with every drawing, so it is worked out before.
    fn widest_columns(&self) -> usize;
}

impl TextLines for OutputSnapshot {
    fn line_count(&self) -> usize {
        self.line_count()
    }

    fn line_text(&self, index: usize) -> Option<&str> {
        self.line(index).map(|line| line.text)
    }

    fn number_of(&self, index: usize) -> u64 {
        self.number_of(index)
    }

    fn index_of(&self, number: u64) -> Option<usize> {
        self.index_of(number)
    }

    fn emptied_count(&self) -> u64 {
        self.emptied_count()
    }

    fn widest_columns(&self) -> usize {
        self.widest_columns()
    }
}
