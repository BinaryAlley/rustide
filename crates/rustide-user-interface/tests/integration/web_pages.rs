//! Integration tests for [`WebPages`].

use std::{io, sync::Arc};

use gpui::{App, TestAppContext};
use parking_lot::Mutex;
use rustide_user_interface::{WebPageOpener, WebPages};

/// An opener that writes down what it is told to open, and fails for addresses with `broken`.
#[derive(Debug, Default)]
struct RecordedPages(Mutex<Vec<String>>);

impl WebPageOpener for RecordedPages {
    fn open(&self, address: &str) -> io::Result<()> {
        self.0.lock().push(address.to_owned());
        if address.contains("broken") { Err(io::Error::other("no browser")) } else { Ok(()) }
    }
}

/// Covers QUICKACT-010: the address of a web page goes to the opener, whose failure comes back.
#[test]
fn open_when_the_address_is_one_of_a_web_page_should_tell_how_it_ended() {
    for (address, is_opened) in [("https://example.com/help", true), ("http://example.com", true), ("https://example.com/broken", false)] {
        // Arrange
        let context = TestAppContext::single();
        let pages = Arc::new(RecordedPages::default());
        let used = Arc::<RecordedPages>::clone(&pages);
        context.update(|app| WebPages::use_opener(app, used));

        // Act
        let opening = context.update(|app: &mut App| WebPages::open(app, address)).expect("it is tried");
        let outcome = context.foreground_executor().block_test(opening);

        // Assert
        assert_eq!(outcome.is_ok(), is_opened, "address: {address}");
        assert_eq!(pages.0.lock().as_slice(), [address]);
    }
}

/// Covers QUICKACT-010: a file, a program or a script is no web page, so nothing is told to open it.
#[test]
fn open_when_the_address_is_no_web_page_should_refuse_it() {
    for address in ["", "file:///C:/Windows/notepad.exe", "notepad.exe", "javascript:alert(1)", " https://example.com", "ms-settings:"] {
        // Arrange
        let context = TestAppContext::single();
        let pages = Arc::new(RecordedPages::default());
        let used = Arc::<RecordedPages>::clone(&pages);
        context.update(|app| WebPages::use_opener(app, used));

        // Act
        let opening = context.update(|app: &mut App| WebPages::open(app, address));
        context.run_until_parked();

        // Assert
        assert!(opening.is_err(), "address: {address}");
        assert!(pages.0.lock().is_empty(), "address: {address}");
    }
}

/// Covers QUICKACT-010: what only begins like the address of a web page has a space, a quotation mark or a control character, or names no computer.
#[test]
fn open_when_the_address_is_not_whole_should_refuse_it() {
    let no_addresses = [
        "https://example.com/a b",
        "https://example.com/a\u{a0}b",
        "https://example.com/\" --flag",
        "https://example.com/\nnotepad.exe",
        "https://example.com/\0",
        "https://example.com/\u{85}",
        "https://",
        "http://",
        "https:///help",
        "https://?help",
        "https://#help",
        "https://\\help",
        "https://:443/help",
        "https://somebody@/help",
        "https://somebody@:443/help",
        "https://[]/help",
    ];
    for address in no_addresses {
        // Arrange
        let context = TestAppContext::single();
        let pages = Arc::new(RecordedPages::default());
        let used = Arc::<RecordedPages>::clone(&pages);
        context.update(|app| WebPages::use_opener(app, used));

        // Act
        let opening = context.update(|app: &mut App| WebPages::open(app, address));
        context.run_until_parked();

        // Assert
        assert!(opening.is_err() && !WebPages::is_address(address), "address: {address:?}");
        assert!(pages.0.lock().is_empty(), "address: {address:?}");
    }
}

/// Covers QUICKACT-010: every form of a whole address counts.
#[test]
fn is_address_when_the_address_is_whole_should_say_so() {
    let addresses = [
        "https://example.com",
        "http://localhost:8080/help?id=CS0246#top",
        "https://somebody@example.com/",
        "http://[::1]:8080/help",
        "https://[::1]",
        "https://example.com/it's/M%C3%BCnchen",
        "https://m\u{fc}nchen.example/",
    ];
    for address in addresses {
        // Act
        let is_address = WebPages::is_address(address);

        // Assert
        assert!(is_address, "address: {address}");
    }
}

/// Covers AGENTS.md rule 30: where nothing can open pages, it says so.
#[test]
fn open_when_there_is_no_opener_should_say_so() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let opening = context.update(|app: &mut App| WebPages::open(app, "https://example.com"));

    // Assert
    assert!(opening.is_err_and(|reason| reason.contains("cannot be opened here")));
}
