//! Unit tests for the addresses of lines at hosting services (GITLINK-047).

use std::{ops::Range, sync::atomic::AtomicBool};

use rustide_text::{LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use super::{committed_lines, permalink};
use crate::{Remote, RepositoryPath};

/// The commit in the addresses.
const COMMIT: &str = "0123abcd";

/// Returns the lines from the one with the number `first` up to the one before `end`, counted from 0.
fn lines(first: usize, end: usize) -> Range<LineIndex> {
    LineIndex::new(first)..LineIndex::new(end)
}

/// Returns the address of `chosen` lines of `path` for the remote with the address `remote`.
fn link(remote: &str, path: &str, chosen: Option<(usize, usize)>) -> Option<String> {
    let page = Remote::new("origin", remote, None).web_page_url()?;
    permalink(&page, COMMIT, &RepositoryPath::from_bytes(path.as_bytes().to_vec()), chosen.map(|(first, end)| lines(first, end)).as_ref())
}

/// Covers GITLINK-047: each service gets the form of its addresses, from the addresses for the web and for SSH.
#[test]
fn permalink_when_the_service_is_known_should_have_its_form() {
    // Arrange
    let github = "https://github.com/owner/shop/blob/0123abcd/src/Cart.cs#L3-L5";
    let gitlab = "https://gitlab.example.com/group/team/shop/-/blob/0123abcd/src/Cart.cs#L3-5";
    let bitbucket = "https://bitbucket.org/owner/shop/src/0123abcd/src/Cart.cs#lines-3:5";
    let azure = "https://dev.azure.com/owner/project/_git/shop?path=/src/Cart.cs&version=GC0123abcd&line=3&lineEnd=6&lineStartColumn=1&lineEndColumn=1";
    let older_azure =
        "https://owner.visualstudio.com/project/_git/shop?path=/src/Cart.cs&version=GC0123abcd&line=3&lineEnd=6&lineStartColumn=1&lineEndColumn=1";
    let cases = [
        ("https://github.com/owner/shop.git", github),
        ("https://GitHub.com/owner/shop/", github),
        ("git@github.com:owner/shop.git", github),
        ("ssh://git@ssh.github.com:443/owner/shop.git", github),
        ("https://gitlab.example.com/group/team/shop.git", gitlab),
        ("git@bitbucket.org:owner/shop.git", bitbucket),
        ("https://dev.azure.com/owner/project/_git/shop", azure),
        ("git@ssh.dev.azure.com:v3/owner/project/shop", azure),
        ("owner@vs-ssh.visualstudio.com:v3/owner/project/shop", azure),
        ("https://owner.visualstudio.com/project/_git/shop", older_azure),
        ("https://github.example.org:8443/owner/shop.git", "https://github.example.org:8443/owner/shop/blob/0123abcd/src/Cart.cs#L3-L5"),
        ("ssh://git@github.example.org:2222/owner/shop.git", "https://github.example.org/owner/shop/blob/0123abcd/src/Cart.cs#L3-L5"),
    ];

    for (remote, expected) in cases {
        // Act
        let found = link(remote, "src/Cart.cs", Some((2, 5)));

        // Assert
        assert_eq!(found.as_deref(), Some(expected), "remote: {remote}");
    }
}

/// Covers GITLINK-047: a single line is named alone, and without lines the address is that of the file.
#[test]
fn permalink_when_there_is_one_line_or_none_should_name_no_range() {
    // Arrange
    let cases = [
        ("https://github.com/owner/shop", "#L3"),
        ("https://gitlab.com/owner/shop", "#L3"),
        ("https://bitbucket.org/owner/shop", "#lines-3"),
        ("https://dev.azure.com/owner/project/_git/shop", "&line=3&lineEnd=4&lineStartColumn=1&lineEndColumn=1"),
    ];

    for (remote, ending) in cases {
        // Act
        let file = link(remote, "Cart.cs", None).expect("the service is known");
        let line = link(remote, "Cart.cs", Some((2, 3)));

        // Assert
        assert_eq!(line, Some(format!("{file}{ending}")), "remote: {remote}");
    }
}

/// Covers GITLINK-047: nothing of a user name, a password, a query or a fragment comes into the address, wherever they stand.
#[test]
fn permalink_when_the_remote_has_credentials_should_never_show_them() {
    // Arrange
    let remotes = [
        "https://ada:s3cret@github.com/owner/shop.git",
        "https://s3cret@dev.azure.com/owner/project/_git/shop",
        "https://github.com/owner/shop.git?token=s3cret#s3cret",
        "https://ada:s3cret/more@github.com/owner/shop.git",
        "https://github:s3cret/more@example.com/owner/shop.git",
        "https://ada:p@s3cret@gitlab.com/owner/shop.git",
    ];

    for remote in remotes {
        // Act
        let found = link(remote, "Cart.cs", Some((0, 1))).unwrap_or_default();

        // Assert
        assert!(!found.contains("s3cret") && !found.contains("ada") && !found.contains('@'), "remote: {remote}, address: {found}");
    }
}

/// Covers GITLINK-047: what has a meaning in an address is escaped in the path of the file.
#[test]
fn permalink_when_the_path_has_special_characters_should_escape_them() {
    // Act
    let found = link("https://github.com/owner/shop", "a b/C#?&%\u{e9}.cs", None);

    // Assert
    assert_eq!(found.as_deref(), Some("https://github.com/owner/shop/blob/0123abcd/a%20b/C%23%3F%26%25%C3%A9.cs"));
}

/// Covers GITLINK-047: there is no address for a host that is not known, or a path that names no repository.
#[test]
fn permalink_when_the_service_is_not_known_should_be_none() {
    let remotes = [
        "https://example.com/owner/shop.git",
        "https://mygithub.com/owner/shop.git",
        "https://code.gitlab-mirror.org/owner/shop.git",
        "https://bitbucket.example.com/scm/owner/shop.git",
        "https://github.com/",
        "https://github.com/owner",
        "https://dev.azure.com/owner/project",
        "https://dev.azure.com/owner/project/_git/",
        "/srv/git/shop.git",
    ];
    for remote in remotes {
        // Act & Assert
        assert_eq!(link(remote, "Cart.cs", Some((0, 1))), None, "remote: {remote}");
    }
}

/// Covers GITLINK-047: an address that only looks like one at a known service gives none, or one at the host that it really names.
#[test]
fn permalink_when_another_host_looks_like_a_known_one_should_never_lead_to_the_known_one() {
    // Arrange
    let cases = [
        ("https://github.com.example.org/owner/shop.git", "github.com.example.org"),
        ("https://github.com@example.org/owner/shop.git", "example.org"),
        ("https://github.com:443@example.org/owner/shop.git", "example.org"),
        ("https://zoe%40github.com:s3cret@example.org/owner/shop.git", "example.org"),
        ("https://example.org/github.com/owner/shop.git", "example.org"),
        ("https://example.org/@github.com/owner/shop.git", "example.org"),
        ("https://example.org?@github.com/owner/shop.git", "example.org"),
        ("https://example.org#@github.com/owner/shop.git", "example.org"),
        ("https://github.com%2eexample.org/owner/shop.git", "github.com.example.org"),
        ("https://bitbucket.org.example.org/owner/shop.git", "bitbucket.org.example.org"),
        ("https://notbitbucket.org/owner/shop.git", "notbitbucket.org"),
        ("https://dev.azure.com.example.org/owner/project/_git/shop", "dev.azure.com.example.org"),
        ("https://notvisualstudio.com/project/_git/shop", "notvisualstudio.com"),
        ("https://owner.visualstudio.com.example.org/project/_git/shop", "owner.visualstudio.com.example.org"),
        ("ssh://github.com@example.org/owner/shop.git", "example.org"),
        ("github.com@example.org:owner/shop.git", "example.org"),
        ("git@example.org:github.com/owner/shop.git", "example.org"),
        ("https://g\u{456}thub.com/owner/shop.git", "g\u{456}thub.com"),
    ];

    for (remote, host) in cases {
        // Act
        let found = link(remote, "Cart.cs", Some((0, 1)));

        // Assert
        let is_at_host = found.as_ref().is_none_or(|address| address.starts_with(&format!("https://{host}/")));
        assert!(is_at_host, "remote: {remote}, address: {found:?}");
    }
}

/// Covers GITLINK-047: what is no web or SSH address has no address at a service, also when it names one.
#[test]
fn permalink_when_the_address_is_not_one_in_the_web_should_be_none() {
    let remotes = [
        "",
        "file:///github.com/owner/shop.git",
        "/srv/github.com/owner/shop.git",
        "C:/github.com/owner/shop.git",
        "C:\\github.com\\owner\\shop.git",
        "\\\\github.com\\owner\\shop.git",
        "javascript:alert(1)//github.com/owner/shop.git",
        "ext::sh -c github.com/owner/shop",
        "https:///github.com/owner/shop.git",
        "https://@/github.com/owner/shop.git",
    ];
    for remote in remotes {
        // Act & Assert
        assert_eq!(link(remote, "Cart.cs", Some((0, 1))), None, "remote: {remote}");
    }
}

/// Covers GITLINK-047: escaped, empty and unusual credentials do not come into the address, and the address stays that of the lines.
#[test]
fn permalink_when_the_credentials_are_written_unusually_should_leave_them_out() {
    // Arrange
    let remotes = [
        "https://zo%65:s3cr%65t@github.com/owner/shop.git",
        "https://:s3cret@github.com/owner/shop.git",
        "https://s3cret:@github.com/owner/shop.git",
        "https://zoe%40example.org:s3cret%2F%23@github.com/owner/shop.git",
        "HTTPS://zoe:s3cret@GITHUB.COM/owner/shop.git",
        "ssh://zoe:s3cret@github.com:2222/owner/shop.git",
        "https://github.com/owner/shop.git?access_token=s3cret&user=zoe",
        "https://github.com/owner/shop?access_token=s3cret/more",
        "https://github.com/owner/shop#s3cret",
    ];

    for remote in remotes {
        // Act
        let found = link(remote, "Cart.cs", Some((0, 1)));

        // Assert
        assert_eq!(found.as_deref(), Some("https://github.com/owner/shop/blob/0123abcd/Cart.cs#L1"), "remote: {remote}");
    }
}

/// Covers GITLINK-047: the port of a web address belongs to the server, and that of an SSH address does not.
#[test]
fn permalink_when_the_address_has_a_port_should_keep_only_that_of_the_web() {
    // Arrange
    let cases = [
        ("https://gitlab.example.com:8443/group/shop.git", "https://gitlab.example.com:8443/group/shop/-/blob/0123abcd/Cart.cs#L1"),
        ("ssh://git@gitlab.example.com:2222/group/shop.git", "https://gitlab.example.com/group/shop/-/blob/0123abcd/Cart.cs#L1"),
    ];

    for (remote, expected) in cases {
        // Act
        let found = link(remote, "Cart.cs", Some((0, 1)));

        // Assert
        assert_eq!(found.as_deref(), Some(expected), "remote: {remote}");
    }
}

/// Covers GITLINK-047: odd characters in the path of a remote never come into the address as they are, where they could end it or begin something else.
#[test]
fn permalink_when_the_remote_has_odd_characters_should_have_none_of_them() {
    // Arrange
    let remotes = [
        "https://github.com/owner/shop name.git",
        "https://github.com/owner/\"><script>shop.git",
        "https://github.com/owner/shop\nhttps://example.org/",
        "https://github.com/owner/shop\u{0}.git",
        "https://github.com/owner/shop\u{202e}.git",
        "https://github.com/owner\\shop/shop.git",
        "git@github.com:owner/shop`x`.git",
    ];

    for remote in remotes {
        // Act
        let found = link(remote, "Cart.cs", Some((0, 1))).unwrap_or_default();

        // Assert
        let is_odd = |character: char| !character.is_ascii_graphic() || "\"<>\\`^{|}".contains(character);
        assert!(!found.contains(is_odd), "remote: {remote:?}, address: {found:?}");
    }
}

/// Covers GITLINK-047: lines are counted as the commit has them. Added ones are left out, and a changed one is what it was.
#[test]
fn committed_lines_when_lines_were_added_or_changed_should_be_those_of_the_commit() {
    // Arrange
    let texts = ["a\nb\nc\nd\n", "a\nX\nY\nb\nC\nd\n"].map(|text| TextSnapshot::new(text, TextVersion::default()));
    let [left, right] = &texts;
    let comparison = TextComparison::try_new(left, right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let cases = [
        ("above the changes", lines(0, 1), Some(lines(0, 1))),
        ("only added ones", lines(1, 3), None),
        ("an added one and the one below", lines(2, 4), Some(lines(1, 2))),
        ("a changed one", lines(4, 5), Some(lines(2, 3))),
        ("below the changes", lines(5, 6), Some(lines(3, 4))),
        ("all", lines(0, 6), Some(lines(0, 4))),
    ];

    for (case, chosen, expected) in cases {
        // Act & Assert
        assert_eq!(committed_lines(&comparison, &chosen), expected, "case: {case}");
    }
}
