//! The [`OptionsPage`] type.

use crate::{OptionsEntry, OptionsItem};

/// A page of the options window with its contents, which a feature hands over with [`crate::register_options_page`].
#[derive(Debug, Clone)]
pub struct OptionsPage {
    /// Its entry in the tree. Where the entry is announced, its identifier says which one the page fills in, and the rest of it is not used.
    pub entry: OptionsEntry,
    /// What is on it, from top to bottom.
    pub contents: Vec<OptionsItem>,
}
