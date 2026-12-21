//! The pictures of commit authors that Rustide has downloaded, and the pictures made from the bytes of a download (GITHISTORY-035).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::{Image, ImageFormat};

use crate::author_picture_url::{PictureAddress, author_picture_address, normalized_email};

/// What the history knows of one commit for finding its authors' pictures (GITHISTORY-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuthorPictureCommit {
    /// The whole id of the commit.
    pub(crate) id: String,
    /// The author's e-mail address.
    pub(crate) author_email: String,
    /// The committer's e-mail address.
    pub(crate) committer_email: String,
}

/// The downloaded pictures of commit authors, by their e-mail address.
#[derive(Debug, Default)]
pub(crate) struct AuthorPictures {
    /// The pictures that arrived, by the normalized e-mail address of their author.
    pictures: HashMap<String, Arc<Image>>,
    /// The normalized e-mail addresses whose picture was asked for, with or without a result.
    requested: HashSet<String>,
}

impl AuthorPictures {
    /// Asks for the picture of the author with `email`, unless it was asked for already, and returns the key of the author and where the picture comes
    /// from. Returns `None` when nothing is to be asked for.
    pub(crate) fn request(&mut self, email: &str) -> Option<(String, PictureAddress)> {
        let key = normalized_email(email)?;
        if !self.requested.insert(key.clone()) {
            return None;
        }
        author_picture_address(&key).map(|address| (key, address))
    }

    /// Keeps `picture` for the author with `key`, or keeps nothing when the download failed.
    pub(crate) fn store(&mut self, key: &str, picture: Option<Image>) {
        if let Some(picture) = picture {
            self.pictures.insert(key.to_owned(), Arc::new(picture));
        }
    }

    /// Returns the picture of the author with `email`, if one arrived.
    pub(crate) fn picture(&self, email: &str) -> Option<Arc<Image>> {
        let key = normalized_email(email)?;
        self.pictures.get(&key).cloned()
    }
}

/// Returns the picture that `bytes` hold when they are a PNG, JPEG, GIF or WebP image, or `None` otherwise.
pub(crate) fn picture_from_bytes(bytes: Vec<u8>) -> Option<Image> {
    let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ImageFormat::Jpeg
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        ImageFormat::Gif
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        ImageFormat::Webp
    } else {
        return None;
    };
    Some(Image::from_bytes(format, bytes))
}

#[cfg(test)]
#[path = "../tests/unit/author_pictures.rs"]
mod tests;
