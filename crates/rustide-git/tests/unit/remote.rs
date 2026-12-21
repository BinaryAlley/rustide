//! Unit tests for [`Remote`] and the page its address stands for (GITREMOTE-021).

use crate::{Remote, git_message::redact_address, remote::browser_url};

/// Covers GITREMOTE-021: web and SSH addresses of a host become an HTTPS page with the same host and path and no user name or password.
#[test]
fn browser_url_when_the_address_is_a_web_or_ssh_address_should_return_the_https_page() {
    // Arrange
    let cases = [
        ("https://github.com/owner/repo.git", Some("https://github.com/owner/repo.git")),
        ("http://example.invalid/shop", Some("https://example.invalid/shop")),
        ("https://ada:s3cret@example.invalid/shop/repo?token=abc#top", Some("https://example.invalid/shop/repo")),
        ("ssh://git@github.com/owner/repo.git", Some("https://github.com/owner/repo.git")),
        ("ssh://git@github.com:2222/owner/repo.git", Some("https://github.com/owner/repo.git")),
        ("git@github.com:owner/repo.git", Some("https://github.com/owner/repo.git")),
        ("github.com:owner/repo.git", Some("https://github.com/owner/repo.git")),
        ("https://***@example.invalid/shop", Some("https://example.invalid/shop")),
    ];

    for (address, expected) in cases {
        // Act
        let url = browser_url(address);

        // Assert
        assert_eq!(url.as_deref(), expected, "case: {address}");
    }
}

/// Covers GITREMOTE-021: an address that is no web or SSH address of a host has no page.
#[test]
fn browser_url_when_the_address_is_no_web_or_ssh_host_should_return_none() {
    // Arrange
    let cases = [
        "",
        "   ",
        "/srv/git/shop.git",
        "../shop.git",
        "C:/repos/shop.git",
        "C:\\repos\\shop.git",
        "\\\\server\\share\\shop.git",
        "file:///C:/repos/shop.git",
        "file:///srv/git/shop.git",
        "git://example.invalid/shop.git",
        "ftp://example.invalid/shop.git",
        "ext::sh -c echo",
        "https://",
        "ssh://git@/shop.git",
        "https://example.invalid/with space",
    ];

    for address in cases {
        // Act
        let url = browser_url(address);

        // Assert
        assert_eq!(url, None, "case: {address:?}");
    }
}

/// Covers GITBASE-036 and GITBASE-091: addresses remove what lies between `://` and `@`, and what follows `?` or `#`; the user of the short SSH form stays.
#[test]
fn redact_address_when_the_address_holds_secrets_should_remove_them() {
    // Arrange
    let cases = [
        ("https://ada:s3cret@example.invalid/shop.git", "https://***@example.invalid/shop.git"),
        ("https://example.invalid/shop.git?token=abc", "https://example.invalid/shop.git***"),
        ("ssh://git@github.com/owner/repo.git", "ssh://***@github.com/owner/repo.git"),
        ("git@github.com:owner/repo.git", "git@github.com:owner/repo.git"),
        ("/srv/git/shop.git", "/srv/git/shop.git"),
    ];

    for (address, expected) in cases {
        // Act
        let redacted = redact_address(address);

        // Assert
        assert_eq!(redacted, expected, "case: {address}");
    }
}

/// Covers GITREMOTE-021 and GITBASE-091: a remote whose fetching address has a query or a fragment still opens its page, and both addresses stay redacted.
#[test]
fn web_page_url_when_the_fetching_address_has_a_query_or_fragment_should_drop_it() {
    // Arrange
    let cases = [
        ("https://example.invalid/shop.git?token=abc", "https://example.invalid/shop.git"),
        ("https://example.invalid/shop.git#top", "https://example.invalid/shop.git"),
        ("ssh://git@example.invalid/owner/shop.git?token=abc", "https://example.invalid/owner/shop.git"),
    ];

    for (address, expected) in cases {
        // Act
        let remote = Remote::new("origin", address, None);
        let url = remote.web_page_url();
        let addresses = (remote.fetch_address, remote.push_address);

        // Assert
        assert_eq!(url.as_deref(), Some(expected), "case: {address}");
        assert!(!addresses.0.contains("token") && !addresses.1.contains("token"), "case: {address}: {addresses:?}");
        assert_eq!(addresses.0, addresses.1, "case: {address}");
    }
}

/// Covers GITREMOTE-021 and GITREMOTE-060: a remote's page comes from its fetching address, and secrets are gone from its addresses.
#[test]
fn web_page_url_when_the_remote_was_made_with_credentials_should_use_the_fetching_address_without_the_user() {
    // Arrange
    let remote = Remote::new("origin", "https://ada:s3cret@example.invalid/shop.git", Some("https://push.example.invalid/shop.git"));

    // Act
    let url = remote.web_page_url();

    // Assert
    assert_eq!(url.as_deref(), Some("https://example.invalid/shop.git"));
    assert_eq!(remote.fetch_address, "https://***@example.invalid/shop.git");
    assert_eq!(remote.push_address, "https://push.example.invalid/shop.git");
}
