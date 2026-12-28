//! Opening pages of the web in the browser of the user: the [`WebPageOpener`] trait and [`WebPages`], which holds the one in use.

use std::{fmt, io, sync::Arc};

use gpui::{App, Global, Task};

/// Opens a page of the web. [`SystemWebPageOpener`] is the one of the desktop. It has to be asked for with [`WebPages::use_opener`]: without one no page is
/// opened, so that no test starts a browser.
pub trait WebPageOpener: fmt::Debug + Send + Sync {
    /// Opens the page at `address`, which is one of a web page ([`WebPages::is_address`]). Called on a background thread.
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

    /// Returns whether `address` is a whole address of a web page: it begins with `https://` or `http://`, names a computer, and has no space, quotation mark or
    /// control character (QUICKACT-010). Only such a one is opened, so only such a one is shown as a link.
    pub fn is_address(address: &str) -> bool {
        let Some(rest) = ["https://", "http://"].iter().find_map(|scheme| address.strip_prefix(scheme)) else { return false };
        if address.contains(|character: char| character.is_whitespace() || character.is_control() || character == '"') {
            return false;
        }
        // Browsers read a backslash as a slash.
        let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
        let place = authority.rsplit('@').next().unwrap_or_default();
        let computer = match place.strip_prefix('[') {
            Some(numbers) => numbers.split(']').next(),
            None => place.split(':').next(),
        };
        computer.is_some_and(|name| !name.is_empty())
    }

    /// Opens the page at `address` in the background. The task tells how that ended.
    ///
    /// # Errors
    ///
    /// Returns why it is not tried: `address` is not one of a web page, or nothing can open pages here.
    pub fn open(app: &App, address: &str) -> Result<Task<io::Result<()>>, String> {
        if !Self::is_address(address) {
            return Err("This is not the address of a web page.".to_owned());
        }
        let opener = app.try_global::<Self>().map(|pages| Arc::clone(&pages.0)).ok_or_else(|| "Web pages cannot be opened here.".to_owned())?;
        let address = address.to_owned();
        Ok(app.background_executor().spawn(async move { opener.open(&address) }))
    }
}
