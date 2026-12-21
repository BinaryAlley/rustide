//! Unit tests for what the author picture downloader asks the servers for (GITHISTORY-035).

use crate::{
    AuthorImageDownloader,
    author_image_downloader::{GITHUB_API_ACCEPT, IMAGE_ACCEPT, SystemAuthorImageDownloader, accept_for},
};

#[test]
fn system_downloader_when_address_is_not_https_should_fail_without_asking_a_server() {
    // Arrange
    let downloader = SystemAuthorImageDownloader;

    // Act
    let error = downloader.download("http://example.invalid/picture.png").expect_err("a plain HTTP address is refused");

    // Assert
    assert!(error.contains("not an HTTPS address"), "the refusal names the reason: {error}");
    assert_eq!(format!("{downloader:?}"), "SystemAuthorImageDownloader");
}

#[test]
fn accept_for_when_address_is_github_api_should_ask_for_json() {
    // Arrange
    let cases = [
        ("https://api.github.com/repos/Owner/Repo/commits/abc", GITHUB_API_ACCEPT),
        ("https://avatars.githubusercontent.com/u/42?v=4&s=64", IMAGE_ACCEPT),
        ("https://www.gravatar.com/avatar/hash?s=64&d=404", IMAGE_ACCEPT),
    ];

    for (url, expected) in cases {
        // Act
        let accept = accept_for(url);

        // Assert
        assert_eq!(accept, expected, "case: {url}");
    }
}
