//! Downloading the picture of a commit author from its web address (GITHISTORY-035).

use std::fmt::{self, Formatter};

use rustide_platform::download_image;

/// The largest picture of an author that is kept, in bytes.
const MAX_PICTURE_BYTES: u64 = 512 * 1024;

/// Downloads a picture from a web address, away from the user interface thread.
pub trait AuthorImageDownloader: Send + Sync + fmt::Debug {
    /// Downloads the picture at `url` and returns its bytes.
    ///
    /// # Errors
    ///
    /// Returns why the picture could not be downloaded.
    fn download(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Downloads pictures from the web with the operating system's certificate store.
pub(crate) struct SystemAuthorImageDownloader;

impl fmt::Debug for SystemAuthorImageDownloader {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("SystemAuthorImageDownloader")
    }
}

impl AuthorImageDownloader for SystemAuthorImageDownloader {
    fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        download_image(url, MAX_PICTURE_BYTES).map_err(|error| error.to_string())
    }
}
