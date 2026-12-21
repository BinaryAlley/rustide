//! Unit tests for the web addresses of author pictures (GITHISTORY-035).

use crate::author_picture_url::{PictureAddress, author_picture_address, normalized_email};

/// Returns the address of `email` whichever kind it is.
fn address_url(email: &str) -> Option<String> {
    author_picture_address(email).map(|address| match address {
        PictureAddress::Direct(url) | PictureAddress::Gravatar(url) => url,
    })
}

#[test]
fn author_picture_address_when_email_is_github_noreply_with_number_should_be_a_direct_github_avatar() {
    // Arrange
    let cases = [
        ("147156862+BinaryAlley@users.noreply.github.com", "https://avatars.githubusercontent.com/u/147156862?s=64"),
        (" 42+some-user@users.noreply.github.com ", "https://avatars.githubusercontent.com/u/42?s=64"),
    ];

    for (email, expected) in cases {
        // Act
        let address = author_picture_address(email);

        // Assert
        assert_eq!(address, Some(PictureAddress::Direct(expected.to_owned())), "case: {email:?}");
    }
}

#[test]
fn author_picture_address_when_email_is_legacy_github_noreply_should_be_a_direct_github_avatar() {
    // Arrange
    let cases = [
        ("octocat@users.noreply.github.com", "https://github.com/octocat.png?size=64"),
        ("Octo-Cat@USERS.NOREPLY.GITHUB.COM", "https://github.com/octo-cat.png?size=64"),
    ];

    for (email, expected) in cases {
        // Act
        let address = author_picture_address(email);

        // Assert
        assert_eq!(address, Some(PictureAddress::Direct(expected.to_owned())), "case: {email:?}");
    }
}

#[test]
fn author_picture_address_when_email_is_other_address_should_be_gravatar_with_its_hash() {
    // Arrange
    let cases = [
        ("test@example.com", "https://www.gravatar.com/avatar/55502f40dc8b7c769880b10874abc9d0?s=64&d=404"),
        ("Ada@Example.org ", "https://www.gravatar.com/avatar/5bfcf2d8e394674550332640d72db509?s=64&d=404"),
    ];

    for (email, expected) in cases {
        // Act
        let address = author_picture_address(email);

        // Assert
        assert_eq!(address, Some(PictureAddress::Gravatar(expected.to_owned())), "case: {email:?}");
    }
}

#[test]
fn author_picture_address_when_email_is_missing_or_malformed_should_have_no_address() {
    // Arrange
    let cases = ["", "   ", "no-at-sign", "@example.com", "user@", "two@@example.com", "user name@example.com", "user@exam\nple.com"];

    for email in cases {
        // Act
        let address = author_picture_address(email);

        // Assert
        assert_eq!(address, None, "case: {email:?}");
    }
}

#[test]
fn author_picture_address_when_noreply_login_has_other_characters_should_not_put_them_in_a_github_address() {
    // Arrange
    let cases =
        ["123+bad/user@users.noreply.github.com", "123+@users.noreply.github.com", "abc+name@users.noreply.github.com", "na me@users.noreply.github.com"];

    for email in cases {
        // Act
        let address = author_picture_address(email);

        // Assert
        let url = address_url(email).unwrap_or_default();
        assert!(matches!(address, None | Some(PictureAddress::Gravatar(_))), "case: {email:?}, address: {address:?}");
        assert!(url.starts_with("https://www.gravatar.com/avatar/") || url.is_empty(), "case: {email:?}, address: {url:?}");
    }
}

#[test]
fn normalized_email_when_called_should_trim_and_lowercase_the_address() {
    // Arrange
    let cases = [("  Ada@Example.ORG ", Some("ada@example.org".to_owned())), ("PLAIN", None), ("", None)];

    for (email, expected) in cases {
        // Act
        let normalized = normalized_email(email);

        // Assert
        assert_eq!(normalized, expected, "case: {email:?}");
    }
}
