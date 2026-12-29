//! What the user does with the values of the open object (MEMPROF-081, MEMPROF-084).

use gpui::{ClipboardItem, Context};

use crate::{memory_analysis::MemoryAnalysis, shown_object::ShownObject, value_list::ValueList};

/// Why there are no values.
const NO_OBJECT: &str = "No object is open.";

/// Why there are none although an object is open.
const NO_VALUES: &str = "The snapshot has no values. The arrow at Take Snapshot takes one with contents.";

impl MemoryAnalysis {
    /// Copies the value that commands call `row`, or without one the whole text of the open object when that is a string. It does not get into the history of
    /// the clipboard, which others can read, because it can be a secret of the program (MEMPROF-144).
    ///
    /// # Errors
    ///
    /// Returns that there is no such value.
    pub(crate) fn copy_value(&self, row: Option<&str>, context: &Context<'_, Self>) -> Result<(), String> {
        let list = self.values()?;
        let copied = match row {
            Some(name) => list.copied(name).ok_or_else(|| format!("The object has no value {name}."))?,
            None if list.text_length().is_some() => list.text(u64::MAX),
            None => return Err("The open object is no string, so that the argument row has to say which value is meant.".to_owned()),
        };
        context.write_to_clipboard(ClipboardItem::new_string(copied));
        Ok(())
    }

    /// Shows more characters of the open string (MEMPROF-084).
    ///
    /// # Errors
    ///
    /// Returns that no string is open, or that all of it is shown.
    pub(crate) fn show_more_text(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_has_more_text()?;
        self.trail.present_mut().and_then(|block| block.object.as_mut()).ok_or(NO_OBJECT)?.show_more_text();
        context.notify();
        Ok(())
    }

    /// Checks that the open object is a string of which not all is shown.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    pub(crate) fn check_has_more_text(&self) -> Result<(), String> {
        let length = self.values()?.text_length().ok_or("The open object is no string.")?;
        let is_cut = self.object().is_some_and(|shown| length > shown.text_end());
        if is_cut { Ok(()) } else { Err("The whole text is shown.".to_owned()) }
    }

    /// Checks that an object with values is open.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn check_has_values(&self) -> Result<(), String> {
        self.values().map(drop)
    }

    /// Returns the values of the open object.
    ///
    /// # Errors
    ///
    /// Returns that no object is open, or that the snapshot has no values.
    fn values(&self) -> Result<ValueList<'_>, String> {
        let shown: &ShownObject = self.object().ok_or(NO_OBJECT)?;
        ValueList::new(shown.heap(), shown.object()).ok_or_else(|| NO_VALUES.to_owned())
    }
}
