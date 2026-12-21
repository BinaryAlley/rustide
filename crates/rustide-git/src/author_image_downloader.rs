//! Downloading the picture of a commit author from its web address (GITHISTORY-035).

use std::fmt::{self, Formatter};

use rustide_platform::download;

use crate::github_commit::GITHUB_API_PREFIX;

/// The largest picture of an author that is kept, in bytes.
const MAX_PICTURE_BYTES: u64 = 512 * 1024;

/// The media types of the pictures that GitHub and Gravatar serve.
const IMAGE_ACCEPT: &str = "image/png, image/jpeg, image/webp, image/gif";

/// The media type that GitHub's public API answers with.
const GITHUB_API_ACCEPT: &str = "application/vnd.github+json";

/// Downloads a picture or a commit's details from a web address, away from the user interface thread.
pub trait AuthorImageDownloader: Send + Sync + fmt::Debug {
    /// Downloads the resource at `url` and returns its bytes.
    ///
    /// # Errors
    ///
    /// Returns why the resource could not be downloaded.
    fn download(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Returns the media type to ask for at `url`: JSON from GitHub's API, and a picture from everywhere else.
fn accept_for(url: &str) -> &'static str {
    if url.starts_with(GITHUB_API_PREFIX) { GITHUB_API_ACCEPT } else { IMAGE_ACCEPT }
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
        download(url, accept_for(url), MAX_PICTURE_BYTES).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "../tests/unit/author_image_downloader.rs"]
mod tests;
