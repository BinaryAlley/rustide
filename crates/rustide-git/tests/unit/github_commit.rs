//! Unit tests for finding GitHub pictures through the commit API (GITHISTORY-035).

use crate::{
    Remote,
    github_commit::{GithubRepository, avatar_url_from_commit, candidate_commit_ids, github_commit_url, github_repository, github_repository_from_page},
};

/// Returns a remote named `name` whose address is `address`.
fn remote(name: &str, address: &str) -> Remote {
    Remote::new(name, address, None)
}

/// Returns the commit ids of `ids` as strings.
fn commit_ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn github_repository_when_origin_is_on_github_should_prefer_it() {
    // Arrange
    let remotes = [remote("upstream", "https://github.com/Other/Project.git"), remote("origin", "https://github.com/ExampleOwner/ExampleRepo.git")];

    // Act
    let repository = github_repository(&remotes);

    // Assert
    assert_eq!(repository, Some(GithubRepository { owner: "ExampleOwner".to_owned(), repo: "ExampleRepo".to_owned() }));
}

#[test]
fn github_repository_when_origin_is_not_on_github_should_use_the_first_github_remote() {
    // Arrange
    let remotes = [
        remote("origin", "https://gitlab.com/example/project.git"),
        remote("upstream", "git@github.com:Team/Project.git"),
        remote("fork", "https://github.com/Someone/Fork"),
    ];

    // Act
    let repository = github_repository(&remotes);

    // Assert
    assert_eq!(repository, Some(GithubRepository { owner: "Team".to_owned(), repo: "Project".to_owned() }));
}

#[test]
fn github_repository_when_no_remote_is_on_github_should_be_none() {
    // Arrange
    let remotes = [remote("origin", "https://gitlab.com/example/project.git"), remote("local", "/srv/git/project.git")];

    // Act
    let repository = github_repository(&remotes);

    // Assert
    assert_eq!(repository, None);
    assert_eq!(github_repository(&[]), None);
}

#[test]
fn github_repository_from_page_when_address_has_extra_or_unsafe_parts_should_be_none() {
    // Arrange
    let cases = [
        "https://github.com/ExampleOwner/ExampleRepo/tree/main",
        "https://github.com/ExampleOwner",
        "https://github.com/ExampleOwner/",
        "https://github.com/Example Owner/ExampleRepo",
        "https://github.com/../ExampleRepo",
        "https://github.com/ExampleOwner/..",
        "https://github.com/ExampleOwner/Repo%2fName",
        "http://github.com/ExampleOwner/ExampleRepo",
        "https://github.com.evil.example/ExampleOwner/ExampleRepo",
        "https://gitlab.com/ExampleOwner/ExampleRepo",
    ];

    for page in cases {
        // Act
        let repository = github_repository_from_page(page);

        // Assert
        assert_eq!(repository, None, "case: {page:?}");
    }
}

#[test]
fn github_repository_from_page_when_address_has_trailing_slash_or_git_suffix_should_accept_it() {
    // Arrange
    let cases = [
        "https://github.com/ExampleOwner/ExampleRepo",
        "https://github.com/ExampleOwner/ExampleRepo/",
        "https://github.com/ExampleOwner/ExampleRepo.git",
        "https://github.com/ExampleOwner/ExampleRepo.git/",
        "https://GitHub.com/ExampleOwner/Example.Project-1_2",
    ];

    for page in cases {
        // Act
        let repository = github_repository_from_page(page);

        // Assert
        assert_eq!(
            repository,
            Some(GithubRepository {
                owner: "ExampleOwner".to_owned(),
                repo: if page.contains("Example.Project-1_2") { "Example.Project-1_2".to_owned() } else { "ExampleRepo".to_owned() },
            }),
            "case: {page:?}"
        );
    }
}

#[test]
fn github_commit_url_when_commit_id_is_whole_should_be_the_commit_api_address() {
    // Arrange
    let repository = GithubRepository { owner: "ExampleOwner".to_owned(), repo: "ExampleRepo".to_owned() };
    let sha = "0123456789abcdef0123456789abcdef01234567";

    // Act
    let url = github_commit_url(&repository, sha);
    let upper = github_commit_url(&repository, &sha.to_uppercase());
    let sha256 = github_commit_url(&repository, &format!("{sha}{}", "ab".repeat(12)));

    // Assert
    assert_eq!(url.as_deref(), Some(format!("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/{sha}").as_str()));
    assert_eq!(upper, url, "an upper-case id names the same commit");
    assert!(sha256.is_some_and(|address| address.ends_with(&"ab".repeat(12))), "a SHA-256 commit id is accepted too");
}

#[test]
fn github_commit_url_when_commit_id_is_short_or_not_hexadecimal_should_be_none() {
    // Arrange
    let repository = GithubRepository { owner: "ExampleOwner".to_owned(), repo: "ExampleRepo".to_owned() };
    let cases = [
        "",
        "0123",
        "0123456789abcdef0123456789abcdef0123456",
        "0123456789abcdef0123456789abcdef0123456g",
        "../../other",
        "0123456789abcdef0123456789abcdef012345678",
    ];

    for sha in cases {
        // Act
        let url = github_commit_url(&repository, sha);

        // Assert
        assert_eq!(url, None, "case: {sha:?}");
    }
}

#[test]
fn candidate_commit_ids_when_given_many_should_be_the_oldest_newest_and_middle_without_repeats() {
    // Arrange
    let cases: [(&[&str], &[&str]); 6] = [
        (&[], &[]),
        (&["newest"], &["newest"]),
        (&["newest", "oldest"], &["oldest", "newest"]),
        (&["newest", "middle", "oldest"], &["oldest", "newest", "middle"]),
        (&["newest", "newer", "middle", "oldest"], &["oldest", "newest", "middle"]),
        (&["newest", "b", "c", "d", "oldest"], &["oldest", "newest", "c"]),
    ];

    for (ids, expected) in cases {
        // Act
        let candidates = candidate_commit_ids(&commit_ids(ids));

        // Assert
        assert_eq!(candidates, commit_ids(expected), "case: {ids:?}");
    }
}

#[test]
fn avatar_url_from_commit_when_author_address_is_known_should_use_the_author_picture_with_size() {
    // Arrange
    let body = br#"{"commit":{"author":{"email":"Ada@Example.org"},"committer":{"email":"other@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/42?v=4"},"committer":{"avatar_url":"https://avatars.githubusercontent.com/u/99?v=4"}}"#;

    // Act
    let url = avatar_url_from_commit(body, " ada@example.org ");
    let plain = avatar_url_from_commit(
        br#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/7"}}"#,
        "ada@example.org",
    );

    // Assert
    assert_eq!(url.as_deref(), Some("https://avatars.githubusercontent.com/u/42?v=4&s=64"));
    assert_eq!(plain.as_deref(), Some("https://avatars.githubusercontent.com/u/7?s=64"));
}

#[test]
fn avatar_url_from_commit_when_committer_address_is_ours_should_use_the_committer_picture() {
    // Arrange
    let body = br#"{"commit":{"author":{"email":"other@example.org"},"committer":{"email":"ADA@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/99?v=4"},"committer":{"avatar_url":"https://avatars.githubusercontent.com/u/42?v=4"}}"#;

    // Act
    let url = avatar_url_from_commit(body, "ada@example.org");

    // Assert
    assert_eq!(url.as_deref(), Some("https://avatars.githubusercontent.com/u/42?v=4&s=64"));
}

#[test]
fn avatar_url_from_commit_when_another_person_has_a_picture_should_not_use_it() {
    // Arrange
    let mismatched = br#"{"commit":{"author":{"email":"other@example.org"},"committer":{"email":"another@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/99?v=4"},"committer":{"avatar_url":"https://avatars.githubusercontent.com/u/98?v=4"}}"#;
    let unmatched_author = br#"{"commit":{"author":{"email":"ada@example.org"},"committer":{"email":"other@example.org"}},"author":null,"committer":{"avatar_url":"https://avatars.githubusercontent.com/u/98?v=4"}}"#;
    let unmatched_committer = br#"{"commit":{"author":{"email":"other@example.org"},"committer":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/99?v=4"},"committer":null}"#;

    // Act
    let results = [
        avatar_url_from_commit(mismatched, "ada@example.org"),
        avatar_url_from_commit(unmatched_author, "ada@example.org"),
        avatar_url_from_commit(unmatched_committer, "ada@example.org"),
    ];

    // Assert
    assert_eq!(results, [None, None, None]);
}

#[test]
fn avatar_url_from_commit_when_picture_address_is_not_a_github_https_address_should_be_none() {
    // Arrange
    let cases = [
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"http://avatars.githubusercontent.com/u/42"}}"#,
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://evil.example/u/42"}}"#,
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com.evil.example/u/42"}}"#,
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/"}}"#,
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/42 #fragment"}}"#,
        r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":42}}"#,
    ];

    for body in cases {
        // Act
        let url = avatar_url_from_commit(body.as_bytes(), "ada@example.org");

        // Assert
        assert_eq!(url, None, "case: {body}");
    }
}

#[test]
fn avatar_url_from_commit_when_body_is_not_json_or_email_is_invalid_should_be_none() {
    // Arrange
    let body = br#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/42"}}"#;
    let cases = [&b"not json"[..], b"", b"[]", b"{\"commit\":42}"];

    // Act
    let results: Vec<Option<String>> = cases.iter().map(|answer| avatar_url_from_commit(answer, "ada@example.org")).collect();

    // Assert
    assert!(results.iter().all(Option::is_none), "{results:?}");
    assert_eq!(avatar_url_from_commit(body, "not an address"), None);
}
