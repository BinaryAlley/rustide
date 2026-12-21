//! The [`FakeAuthorImageDownloader`] type.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use parking_lot::Mutex;

use crate::AuthorImageDownloader;

/// A small, valid PNG picture: one pixel, transparent.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06,
    0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC, 0xCF, 0xC0, 0x50, 0x0F, 0x00, 0x04, 0x85,
    0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// What the download of one address returned.
type DownloadAnswer = Result<Vec<u8>, String>;

/// A downloader that answers every request at once with a one-pixel PNG picture, unless it is told to fail, and records the addresses it was asked for.
#[derive(Debug, Clone, Default)]
pub struct FakeAuthorImageDownloader {
    /// The addresses asked for, in order.
    requests: Arc<Mutex<Vec<String>>>,
    /// Whether every download fails.
    fails: Arc<AtomicBool>,
    /// What the download of a given address returns instead of the default answer.
    answers: Arc<Mutex<HashMap<String, DownloadAnswer>>>,
    /// How many downloads ended.
    finished: Arc<AtomicUsize>,
}

impl FakeAuthorImageDownloader {
    /// Creates a downloader that answers every request with the picture.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every later download fail.
    pub fn fail_every_download(&self) {
        self.fails.store(true, Ordering::Relaxed);
    }

    /// Makes the download of `url` return `body`.
    pub fn answer(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.answers.lock().insert(url.to_owned(), Ok(body.into()));
    }

    /// Makes the download of `url` fail.
    pub fn fail_url(&self, url: &str) {
        self.answers.lock().insert(url.to_owned(), Err(format!("{url} was not found")));
    }

    /// Returns the addresses that were asked for, in order.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().clone()
    }

    /// Returns how many downloads ended, with a picture or with a failure.
    pub fn finished_downloads(&self) -> usize {
        self.finished.load(Ordering::Relaxed)
    }
}

impl AuthorImageDownloader for FakeAuthorImageDownloader {
    fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        self.requests.lock().push(url.to_owned());
        let answer = if let Some(answer) = self.answers.lock().get(url).cloned() {
            answer
        } else if self.fails.load(Ordering::Relaxed) {
            Err("the picture could not be downloaded".to_owned())
        } else if url.starts_with("https://api.github.com/") {
            Err(format!("{url} was not found"))
        } else {
            Ok(PNG.to_vec())
        };
        self.finished.fetch_add(1, Ordering::Relaxed);
        answer
    }
}
