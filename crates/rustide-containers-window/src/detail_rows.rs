//! The [`DetailRows`] and [`DetailContent`] types.

use std::sync::Arc;

use rustide_user_interface::ListRows;

use crate::{container_description::ContainerDescription, detail_tab::DetailTab, detail_table::DetailTable, image_description::ImageDescription};

/// What was read for the detail tabs of the selected container or image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DetailContent {
    /// The description of a container, which serves five tabs (CONTAINERS-013).
    Container(Arc<ContainerDescription>),
    /// The description of an image, which serves two tabs.
    Image(Arc<ImageDescription>),
    /// One table: the layers of an image, or the lines of a container's log.
    Table(Arc<DetailTable>),
}

impl DetailContent {
    /// Returns the table that `tab` shows of the content, or `None` when the content has none for it.
    pub(crate) fn table(&self, tab: DetailTab) -> Option<&DetailTable> {
        match self {
            Self::Container(description) => match tab {
                DetailTab::Environment => Some(&description.environment),
                DetailTab::Labels => Some(&description.labels),
                DetailTab::Ports => Some(&description.ports),
                DetailTab::Volumes => Some(&description.volumes),
                DetailTab::Details => Some(&description.details),
                DetailTab::Files | DetailTab::Logs | DetailTab::Layers => None,
            },
            Self::Image(description) => match tab {
                DetailTab::Labels => Some(&description.labels),
                DetailTab::Details => Some(&description.details),
                DetailTab::Environment | DetailTab::Ports | DetailTab::Volumes | DetailTab::Files | DetailTab::Logs | DetailTab::Layers => None,
            },
            Self::Table(table) => match tab {
                DetailTab::Logs | DetailTab::Layers => Some(table),
                DetailTab::Environment | DetailTab::Labels | DetailTab::Ports | DetailTab::Volumes | DetailTab::Files | DetailTab::Details => None,
            },
        }
    }
}

/// The rows that the selected detail tab shows. A clone shares them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailRows {
    /// What was read, if anything.
    content: Option<DetailContent>,
    /// The tab that is shown of it.
    tab: DetailTab,
    /// The row with the longest text, for a tab that shows lines of text.
    widest: Option<usize>,
}

impl DetailRows {
    /// Creates the rows that `tab` shows of `content`.
    pub(crate) fn new(content: Option<DetailContent>, tab: DetailTab) -> Self {
        let mut rows = Self { content, tab, widest: None };
        if tab.columns().is_empty() {
            let lengths = rows.table().into_iter().flat_map(|table| table.rows.iter()).map(|row| row.first().map_or(0, String::len));
            rows.widest = lengths.enumerate().max_by_key(|(_, length)| *length).map(|(position, _)| position);
        }
        rows
    }

    /// Returns the tab that the rows are of.
    pub(crate) const fn tab(&self) -> DetailTab {
        self.tab
    }

    /// Returns the table that the tab shows, or `None` when what was read has none for it.
    pub(crate) fn table(&self) -> Option<&DetailTable> {
        self.content.as_ref()?.table(self.tab)
    }

    /// Returns the cells of the row at `position`, or none past the last row.
    pub(crate) fn cells(&self, position: usize) -> &[String] {
        self.table().and_then(|table| table.rows.get(position)).map_or(&[], Vec::as_slice)
    }
}

impl ListRows for DetailRows {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.table().map_or(0, |table| table.rows.len())
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        (position < self.row_count()).then_some(position)
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.key_at(key)
    }

    fn widest_row(&self) -> Option<usize> {
        self.widest
    }
}
