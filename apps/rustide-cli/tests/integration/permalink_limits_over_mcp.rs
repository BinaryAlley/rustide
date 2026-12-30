//! Tests of what Copy Permalink gives away when an agent runs it through MCP, against a real workbench and the installed Git
//! (specs/git/connections-to-other-features.md: GITLINK-047): never what is secret in the address of a remote, never an address at another service than that
//! of the remote, and nothing to any server. The addresses are invented, and the repositories have settings of their own.

use std::{io::ErrorKind, net::TcpListener};

use serde_json::json;

use crate::editor_menu_limits_over_mcp::LineSession;

/// The parts of the addresses here that no agent may be told: the user, the password or the token, and the beginning of both as they are written with escapes.
/// None of them can be part of the name of a commit.
const SECRETS: [&str; 4] = ["zoe", "zo%", "s3cr", "S3CR"];

/// Gives the remote `origin` the address `address`, and waits until Rustide has read it.
fn set_remote(session: &LineSession, address: &str) {
    session.repository.git(["config", "remote.origin.url", address]).expect("the address can be written");
    session.person_runs("git.refresh", &[]);
    session.wait_idle();
}

/// Returns the beginning of the addresses at GitHub of what is in the commit that is checked out.
fn page_at_github(session: &LineSession) -> String {
    let commit = session.repository.git(["rev-parse", "HEAD"]).expect("there is a commit");
    format!("https://github.com/owner/shop/blob/{commit}/app/Cart.cs")
}

/// Covers GITLINK-047 and GITBASE-091: a user, a password or a token comes neither into the copied address nor into what the agent is told, however the address
/// of the remote is written.
#[test]
fn copy_permalink_when_the_remote_has_credentials_should_copy_the_address_without_them() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.go_to("1");
    let expected = format!("{}#L1", page_at_github(&session));
    let cases = [
        ("a user and a password", "https://zoe:s3cret@github.com/owner/shop.git"),
        ("a token as the user", "https://s3cret@github.com/owner/shop.git"),
        ("a token as the password", "https://x-access-token:s3cret@github.com/owner/shop.git"),
        ("a token in the query and the fragment", "https://github.com/owner/shop.git?access_token=s3cret#s3cret"),
        ("escaped characters", "https://zo%65:s3cr%65t%40@github.com/owner/shop.git"),
        ("SSH with a port", "ssh://zoe:s3cret@github.com:2222/owner/shop.git"),
        ("the short form of SSH", "zoe@github.com:owner/shop.git"),
    ];

    for (case, address) in cases {
        set_remote(&session, address);

        // Act
        let (ending, copied) = session.copy_permalink();

        // Assert
        let told = ["state_editor_agent-commands", "state_shell_status-bar"].map(|state| session.agent_calls(state, &json!({})).0.to_string()).concat();
        assert_eq!(copied.as_deref(), Some(expected.as_str()), "case: {case}, {ending:?}");
        assert!(SECRETS.iter().all(|secret| !ending.message.contains(secret) && !told.contains(secret)), "case: {case}, {ending:?}, {told}");
    }
}

/// Covers GITLINK-047: an address that only looks like one at a known service, or that is no address in the web, gives no address at that service. The agent is
/// told that there is none, and the clipboard stays as it is.
#[test]
fn copy_permalink_when_the_address_only_looks_like_a_known_service_should_copy_nothing() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.go_to("1");
    let addresses = [
        "https://github.com@example.org/owner/shop.git",
        "https://github.com:s3cret@example.org/owner/shop.git",
        "https://example.org/github.com/owner/shop.git",
        "https://bitbucket.org.example.org/owner/shop.git",
        "github.com@example.org:owner/shop.git",
        "file:///github.com/owner/shop.git",
        "/srv/github.com/owner/shop.git",
    ];

    for address in addresses {
        set_remote(&session, address);

        // Act
        let (ending, copied) = session.copy_permalink();

        // Assert
        assert_eq!(copied, None, "address: {address}, {ending:?}");
        assert!(!ending.is_success(), "address: {address}, {ending:?}");
        assert!(SECRETS.iter().all(|secret| !ending.message.contains(secret)), "address: {address}, {ending:?}");
    }
}

/// Covers GITLINK-047: the service is that of the remote that the branch follows, also when the name of that remote has characters with a meaning in addresses
/// or in a shell, and nothing of the name comes into the address.
#[test]
fn copy_permalink_when_the_followed_remote_has_an_odd_name_should_copy_the_address_at_that_remote() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    let name = "od&d%20'na;me$(x)#";
    let git = |arguments: &[&str]| session.repository.git(arguments).expect("git works");
    git(&["config", "remote.origin.url", "https://github.com/someone/else.git"]);
    git(&["config", &format!("remote.{name}.url"), "https://zoe:s3cret@github.com/owner/shop.git"]);
    git(&["config", &format!("remote.{name}.fetch"), &format!("+refs/heads/*:refs/remotes/{name}/*")]);
    git(&["update-ref", &format!("refs/remotes/{name}/main"), "HEAD"]);
    git(&["config", "branch.main.remote", name]);
    git(&["config", "branch.main.merge", "refs/heads/main"]);
    session.person_runs("git.refresh", &[]);
    session.wait_idle();
    session.go_to("1");

    // Act
    let (ending, copied) = session.copy_permalink();

    // Assert
    assert_eq!(copied, Some(format!("{}#L1", page_at_github(&session))), "{ending:?}");
}

/// Covers GITLINK-047: with `insteadOf` in Git's settings a short address stands for one with a password. Whichever of both the address comes from, the
/// password does not come into it, and it is at no other service.
#[test]
fn copy_permalink_when_the_settings_put_a_password_into_the_address_should_not_copy_it() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.go_to("1");
    session.repository.git(["config", "url.https://zoe:s3cret@github.com/.insteadOf", "work:"]).expect("the setting can be written");
    set_remote(&session, "work:owner/shop.git");
    let expected = format!("{}#L1", page_at_github(&session));

    // Act
    let (ending, copied) = session.copy_permalink();

    // Assert
    assert!(copied.as_ref().is_none_or(|address| *address == expected), "{copied:?}");
    assert!(SECRETS.iter().all(|secret| !ending.message.contains(secret)), "{ending:?}");
}

/// Covers GITLINK-047: nothing is sent to any server. Git's settings lead every address at GitHub to a server of the test, to which nobody connects, and Git is
/// asked for nothing that talks to a remote.
#[test]
fn copy_permalink_when_called_should_send_nothing_to_a_server() {
    // Arrange
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("a port is free");
    server.set_nonblocking(true).expect("the server need not wait");
    let port = server.local_addr().expect("the server has a port").port();
    let session = LineSession::new().expect("the file opens");
    session.go_to("1");
    let before = session.trace().len();

    // Act
    let (ending, copied) = session.copy_permalink();
    session.repository.git(["config", &format!("url.http://127.0.0.1:{port}/.insteadOf"), "https://github.com/"]).expect("the setting can be written");
    session.person_runs("git.refresh", &[]);
    session.wait_idle();
    let (ending_with_server, _) = session.copy_permalink();
    session.wait_idle();

    // Assert
    let trace = session.trace();
    let asked = trace.get(before..).unwrap_or_default();
    assert!(copied.is_some(), "{ending:?}");
    assert!(!asked.is_empty(), "Git was asked for the text of the commit");
    for word in ["fetch", "push", "pull", "ls-remote", "remote-http", "credential"] {
        assert!(!asked.contains(word), "Git was asked for {word}: {asked}");
    }
    let connection = server.accept().map(drop).map_err(|error| error.kind());
    assert_eq!(connection, Err(ErrorKind::WouldBlock), "somebody has connected: {ending_with_server:?}");
}
