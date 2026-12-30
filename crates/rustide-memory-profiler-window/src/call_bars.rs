//! The [`CallBars`] type.

use rustide_heap_snapshot::{AllocationEstimate, AllocationTree};
use serde_json::{Value, json};

use crate::{
    dominator_chart::{ChartPart, DominatorChart},
    numbers::{to_number, to_place},
};

/// A tree of calls as bars below each other, each as wide as its share of the uppermost one (MEMPROF-092). It is worked out when that changes, and only what is
/// wide enough to be seen is in it, so that its size does not grow with the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallBars {
    /// The row that has the whole width, or `None` for everything.
    pub(crate) middle: Option<u32>,
    /// How much that is.
    pub(crate) whole: AllocationEstimate,
    /// The bars.
    pub(crate) chart: DominatorChart,
    /// The selected row.
    pub(crate) selected: Option<u32>,
}

impl CallBars {
    /// Returns the bars of `tree`, all of which is `total`, with the row `middle` as the uppermost one, which is selected then.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn new(tree: &AllocationTree, total: AllocationEstimate, middle: Option<u32>) -> Result<Self, String> {
        let (whole, below) = match middle {
            None => (total, tree.roots()),
            Some(number) => {
                let row = tree.rows().get(to_place(number)).ok_or("There is no such row.")?;
                (row.total, row.children.clone())
            }
        };
        let mut chart = DominatorChart::default();
        let mut level = vec![(None::<ChartPart>, below, whole.bytes)];
        while !level.is_empty() {
            let mut next = Vec::new();
            for (parent, children, bytes) in level {
                let start = to_number(children.start);
                let rows = tree.rows().get(children).unwrap_or_default();
                let sizes = (start..).zip(rows).map(|(number, row)| (number, row.total.bytes));
                let parts = chart.add_rows(parent, sizes, (bytes, whole.bytes));
                next.extend(parts.into_iter().filter_map(|part| {
                    let row = tree.rows().get(to_place(part.row?)).filter(|row| !row.children.is_empty())?;
                    Some((Some(part), row.children.clone(), row.total.bytes.saturating_sub(row.own.bytes)))
                }));
            }
            level = next;
        }
        Ok(Self { middle, whole, chart, selected: middle })
    }

    /// Returns it as state, with the bars of the uppermost levels (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        json!({ "middle": self.middle, "levels": self.chart.level_count(), "bars": self.chart.parts().len(), "selected": self.selected })
    }
}

#[cfg(test)]
#[path = "../tests/unit/call_bars.rs"]
mod tests;
