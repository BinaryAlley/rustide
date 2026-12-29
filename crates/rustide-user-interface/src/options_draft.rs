//! The [`OptionsDraft`] type: what a feature changes on its pages of the options window that is not a setting (OPTIONS-077).

use gpui::{App, Global};

use crate::options_window::OptionsWindow;

/// How the options window works with a feature whose pages change something else than settings, such as a file that other programs read too (OPTIONS-077).
///
/// The feature keeps what the user has changed, and shows it with [`crate::OptionsItem::Following`]. The window says when that begins and ends. It calls
/// [`Self::begin`] when one of the pages is shown for the first time after the window was opened. OK calls [`Self::check`] and, when nothing is wrong anywhere,
/// closes the window and calls [`Self::accept`]; Cancel closes it and calls [`Self::cancel`]. None of them is called for pages that were not shown. They run on
/// the user interface thread, so what takes time goes to the background, and what comes of it later is said in the status bar.
#[derive(Debug, Clone, Copy)]
pub struct OptionsDraft {
    /// The page to go to when something is wrong. It also identifies the draft.
    pub page: &'static str,
    /// The other pages that change the same.
    pub other_pages: &'static [&'static str],
    /// Forgets what is left from before and begins to read what the pages show.
    pub begin: fn(&mut App),
    /// Takes over what stands in the boxes, and says what is wrong with it. OK then saves nothing and the window stays open (OPTIONS-054).
    pub check: fn(&mut App) -> Result<(), String>,
    /// Begins to save what was changed.
    pub accept: fn(&mut App),
    /// Forgets what was changed.
    pub cancel: fn(&mut App),
}

/// The drafts that are registered.
#[derive(Debug, Default)]
struct OptionsDrafts(Vec<OptionsDraft>);

impl Global for OptionsDrafts {}

impl OptionsDraft {
    /// Returns the drafts that are registered.
    pub(crate) fn all(app: &App) -> Vec<Self> {
        app.try_global::<OptionsDrafts>().map_or_else(Vec::new, |drafts| drafts.0.clone())
    }

    /// Returns whether `page` is one of its pages.
    pub(crate) fn has_page(&self, page: &str) -> bool {
        self.page == page || self.other_pages.contains(&page)
    }
}

/// Registers `draft` for the pages of a feature. One for the same page takes the place of the earlier one.
pub fn register_options_draft(app: &mut App, draft: OptionsDraft) {
    let drafts = &mut app.default_global::<OptionsDrafts>().0;
    drafts.retain(|other| other.page != draft.page);
    drafts.push(draft);
}

/// Shows the page of the options window anew, because something that it follows has changed. A feature calls it when its draft changes.
pub fn refresh_options_page(app: &mut App) {
    if OptionsWindow::is_open(app) {
        // Whoever observes the window hears of every use that could have changed it.
        app.default_global::<OptionsWindow>();
    }
}
