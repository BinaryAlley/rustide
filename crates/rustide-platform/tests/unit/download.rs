//! Unit tests for [`download`](crate::download) and the errors it reports.

use crate::{DownloadError, download, download::download_error};

/// The media type that the tests ask for.
const ACCEPT: &str = "image/png";

#[test]
fn download_when_address_is_not_https_should_refuse_it_without_downloading() {
    // Arrange
    let cases = ["http://example.com/picture.png", "file:///etc/passwd", "", "ftp://example.com/picture.png"];

    for url in cases {
        // Act
        let result = download(url, ACCEPT, 1_024);

        // Assert
        assert_eq!(result, Err(DownloadError::NotHttps { url: url.to_owned() }), "case: {url:?}");
    }
}

#[test]
fn download_error_when_server_refused_should_name_the_status() {
    // Arrange
    let url = "https://example.com/picture.png";

    // Act
    let error = download_error(url, 1_024, ureq::Error::StatusCode(404));

    // Assert
    assert_eq!(error, DownloadError::Refused { url: url.to_owned(), status: 404 });
}

#[test]
fn download_error_when_body_exceeded_the_limit_should_say_too_large() {
    // Arrange
    let url = "https://example.com/picture.png";

    // Act
    let error = download_error(url, 1_024, ureq::Error::BodyExceedsLimit(1_025));

    // Assert
    assert_eq!(error, DownloadError::TooLarge { url: url.to_owned(), limit: 1_024 });
}

#[test]
fn download_error_when_connection_failed_should_keep_the_reason() {
    // Arrange
    let url = "https://example.com/picture.png";

    // Act
    let error = download_error(url, 1_024, ureq::Error::HostNotFound);

    // Assert
    assert!(matches!(error, DownloadError::Failed { .. }), "unexpected error: {error:?}");
    assert!(error.to_string().contains(url), "the address is named: {error}");
}
