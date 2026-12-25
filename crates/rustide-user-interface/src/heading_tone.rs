//! The [`HeadingTone`] type, and what dims the headings of a list while the debugged program runs.

use gpui::{App, Entity, Subscription};
use rustide_theme::{ThemeColor, ThemeColors};

use crate::{ColumnList, DebugPhase, DebugService, ListRows};

/// The color of the names in the headings of a [`ColumnList`] and of the mark of what its rows are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HeadingTone {
    /// The color of headings.
    #[default]
    Usual,
    /// That of faded text, while what the list shows is not up to date (THEMEDARK-722).
    Dimmed,
}

impl HeadingTone {
    /// Returns the color.
    pub(crate) const fn color(self, colors: &ThemeColors) -> ThemeColor {
        match self {
            Self::Usual => colors.column_heading_text,
            Self::Dimmed => colors.list_faded_text,
        }
    }
}

/// Dims the headings of `list` while the debugged program runs, for a window that shows something of a paused one (DEBUGRUN-119, VARIABLES-089). This holds for
/// as long as the owner keeps the subscription.
pub fn dim_headings_while_running<Rows: ListRows>(list: &Entity<ColumnList<Rows>>, app: &mut App) -> Subscription {
    let dimmed = list.downgrade();
    let follow = move |follow_app: &mut App| {
        let tone = if DebugService::phase(follow_app) == DebugPhase::Running { HeadingTone::Dimmed } else { HeadingTone::Usual };
        if let Some(shown) = dimmed.upgrade() {
            shown.update(follow_app, |this, context| this.set_heading_tone(tone, context));
        }
    };
    follow(app);
    let debug = DebugService::global(app);
    app.observe(&debug, move |_, observer_app| follow(observer_app))
}

#[cfg(test)]
#[path = "../tests/unit/heading_tone.rs"]
mod tests;
