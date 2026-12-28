//! Opening pages of the web in the browser of the user: the [`WebPageOpener`] trait and [`WebPages`], which holds the one in use.

use std::{fmt, io, sync::Arc};

use gpui::{App, Global, Task};

/// Opens a page of the web. [`SystemWebPageOpener`] is the one of the desktop. It has to be asked for with [`WebPages::use_opener`]: without one no page is
/// opened, so that no test starts a browser.
pub trait WebPageOpener: fmt::Debug + Send + Sync {
    /// Opens the page at `address`, which begins with `https://` or `http://`. Called on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why no browser was started.
    fn open(&self, address: &str) -> io::Result<()>;
}

/// Opens pages in the browser that the user has chosen in the operating system.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemWebPageOpener;

impl WebPageOpener for SystemWebPageOpener {
    fn open(&self, address: &str) -> io::Result<()> {
        rustide_platform::open_url(address)
    }
}

/// What opens the pages that links in Rustide lead to.
#[derive(Debug)]
pub struct WebPages(Arc<dyn WebPageOpener>);

impl Global for WebPages {}

impl WebPages {
    /// Lets `opener` open the pages from now on.
    pub fn use_opener(app: &mut App, opener: Arc<dyn WebPageOpener>) {
        app.set_global(Self(opener));
    }

    /// Opens the page at `address` in the background. The task tells how that ended.
    ///
    /// # Errors
    ///
    /// Returns why it is not tried: `address` is not one of a web page, or nothing can open pages here.
    pub fn open(app: &App, address: &str) -> Result<Task<io::Result<()>>, String> {
        if !address.starts_with("https://") && !address.starts_with("http://") {
            return Err("This is not the address of a web page.".to_owned());
        }
        let opener = app.try_global::<Self>().map(|pages| Arc::clone(&pages.0)).ok_or_else(|| "Web pages cannot be opened here.".to_owned())?;
        let address = address.to_owned();
        Ok(app.background_executor().spawn(async move { opener.open(&address) }))
    }
}
