//! The [`KindPage`] type.

use std::sync::Arc;

use rustide_user_interface::TextByReader;

use crate::{
    kind_filters::{KindFilter, KindFilters},
    kind_listings::DialogListing,
    kind_request::ListedKinds,
    kind_rows::KindRows,
    kind_search::KindSearch,
};

/// The first page of the dialog, where the kind of the project is chosen: the kinds, and what is looked for among them (NEWPROJ-010 to NEWPROJ-019).
#[derive(Debug, Clone)]
pub(crate) struct KindPage {
    /// The rows of the list.
    rows: KindRows,
    /// What is searched for.
    search: Arc<KindSearch>,
    /// What the filters are set to.
    filters: KindFilters,
    /// Whether the .NET SDK is still being asked.
    is_listing: bool,
    /// Why nobody knows the kinds, if that is so.
    failure: Option<TextByReader>,
}

impl KindPage {
    /// Creates the page with the `filters` of the last time and the kinds that were known then, while the .NET SDK is asked for those of now.
    pub(crate) fn new(known: Option<&ListedKinds>, filters: KindFilters) -> Self {
        let rows = known.map_or_else(KindRows::default, |listed| KindRows::new(&listed.kinds));
        let mut page = Self { rows, search: Arc::default(), filters, is_listing: true, failure: None };
        page.show();
        page
    }

    /// Returns the rows of the list.
    pub(crate) const fn rows(&self) -> &KindRows {
        &self.rows
    }

    /// Returns what the filters are set to.
    pub(crate) const fn filters(&self) -> &KindFilters {
        &self.filters
    }

    /// Returns what was typed into the search box.
    pub(crate) fn search_text(&self) -> &str {
        self.search.text()
    }

    /// Returns whether the .NET SDK is still being asked for its kinds.
    pub(crate) const fn is_listing(&self) -> bool {
        self.is_listing
    }

    /// Takes over how the listing is now.
    pub(crate) fn follow(&mut self, listing: &DialogListing) {
        self.is_listing = *listing == DialogListing::Running;
        match listing {
            DialogListing::Running => return,
            DialogListing::Listed(listed) => {
                self.rows = KindRows::new(&listed.kinds);
                self.failure = None;
            }
            DialogListing::Failed(message) => {
                self.rows = KindRows::default();
                self.failure = Some(message.clone());
            }
        }
        self.show();
    }

    /// Looks for `text`.
    pub(crate) fn set_search(&mut self, text: &str) {
        self.search = Arc::new(KindSearch::new(text));
        self.show();
    }

    /// Sets `filter` to `value`, or to its first row, which leaves out nothing.
    ///
    /// # Errors
    ///
    /// Returns that no kind has the value.
    pub(crate) fn set_filter(&mut self, filter: KindFilter, value: Option<&str>) -> Result<(), String> {
        if let Some(wanted) = value
            && !self.rows.values(filter).iter().any(|known| known == wanted)
        {
            return Err(format!("No kind of project has {wanted} as its {}.", filter.word()));
        }
        self.filters.set(filter, value.map(str::to_owned));
        self.show();
        Ok(())
    }

    /// Empties the search and sets the filters back.
    pub(crate) fn clear(&mut self) {
        self.search = Arc::default();
        self.filters = KindFilters::none();
        self.show();
    }

    /// Returns what stands in the place of the list while it has no rows (NEWPROJ-016, NEWPROJ-046).
    pub(crate) fn message(&self) -> Option<TextByReader> {
        if self.rows.shown_rows().next().is_some() {
            return None;
        }
        if self.failure.is_some() {
            return self.failure.clone();
        }
        Some(TextByReader::new(match (self.rows.has_none(), self.is_listing) {
            (true, true) => "Asking the .NET SDK for its kinds of projects...",
            (true, false) => "The .NET SDK offers no kinds of projects.",
            (false, _) => "No kind of project has all of this.",
        }))
    }

    /// Shows the rows that the search and the filters leave.
    fn show(&mut self) {
        self.rows.show(&self.search, &self.filters);
    }
}
