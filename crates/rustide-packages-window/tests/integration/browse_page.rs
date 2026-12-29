//! Behavior tests for the page Browse.

use rustide_host_protocol::MessageToHost;
use serde_json::{Value, json};

use crate::{
    packages_shell::{LIBRARY, PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// Returns the shell with the window on Browse, where `text` was searched for.
///
/// # Panics
///
/// Panics when the shell cannot be started, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that does not start must fail the test that needs it")]
fn browsing(answers: ShopHost, text: &str) -> PackagesShell {
    let shell = PackagesShell::with_window(answers).expect("the shell starts");
    shell.run("packages.search", &[("text", text)]);
    shell.run("packages.show-page", &[("page", "browse")]);
    shell.settle();
    shell
}

/// Covers NUGET-011, NUGET-047 and NUGET-070: each source that is switched on is asked once; a package that both have is one row where it was found first, with
/// the highest version and what only the other says.
#[test]
fn browse_when_several_sources_answer_should_join_their_results() {
    // Act
    let shell = browsing(ShopHost::default(), "tea");

    // Assert
    assert_eq!(shell.searches(), [("River".to_owned(), "tea".to_owned()), ("Lake".to_owned(), "tea".to_owned())]);
    assert_eq!(shell.column("name"), ["River.tea", "Common", "Lake.tea"]);
    assert_eq!(shell.column("version"), ["1.0.0", "1.10.0", "1.0.0"]);
    assert_eq!(shell.column("source"), ["River", "Lake", "Lake"]);
    assert_eq!(shell.column("downloadCount"), [json!(187), json!(187), Value::Null]);
    assert_eq!(shell.state("/earlierSearches"), json!(["tea"]));
}

/// Covers NUGET-070: while somebody types nothing is asked; afterwards only the last text is.
#[test]
fn search_when_typed_quickly_should_ask_only_for_the_last_text() {
    // Arrange
    let shell = browsing(ShopHost::default(), "");

    // Act
    for text in ["t", "te", "tea"] {
        shell.run("packages.search", &[("text", text)]);
    }
    let while_typing = (shell.state("/isLoading"), shell.column("name"));
    shell.settle();

    // Assert
    assert_eq!(while_typing, (true.into(), Vec::new()));
    let texts: Vec<String> = shell.searches().into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["", "", "tea", "tea"]);
}

/// Covers NUGET-038 and NUGET-047: one source that fails is named, and the results of the others are there.
#[test]
fn browse_when_one_source_fails_should_show_the_others() {
    // Act
    let shell = browsing(ShopHost { unreachable_source: Some("Lake"), ..ShopHost::default() }, "tea");

    // Assert
    assert_eq!(shell.column("name"), ["River.tea", "Common"]);
    assert_eq!(shell.state("/sourceTroubles/0/source"), "Lake");
}

/// Covers NUGET-011: more results are loaded when the end is in view or on request, from the sources that have more, until there are none.
#[test]
fn show_rows_when_the_end_is_in_view_should_load_more() {
    // Arrange
    let shell = browsing(ShopHost::default(), "tea");

    // Act
    shell.run("packages.show-rows", &[("first", "0"), ("count", "10")]);
    shell.settle();

    // Assert
    assert_eq!(shell.column("name"), ["River.tea", "Common", "River.Second", "Lake.tea"]);
    assert_eq!(shell.state("/mayHaveMore"), false);
    assert!(failure_of(shell.run("packages.load-more", &[])).contains("no more results"));
}

/// Covers NUGET-052: the pictures of the rows in view are loaded, and no others.
#[test]
fn show_rows_when_some_rows_are_in_view_should_load_only_their_pictures() {
    // Arrange
    let shell = browsing(ShopHost::default(), "tea");

    // Act
    shell.run("packages.show-rows", &[("first", "0"), ("count", "1")]);
    shell.wait_until(|observed| observed.column("picture").first().is_some_and(Value::is_object));

    // Assert
    assert_eq!(shell.column("picture"), [json!({ "format": "png", "size": 8 }), Value::Null, Value::Null]);
}

/// Covers NUGET-005, NUGET-007 and NUGET-047: the chosen source alone is asked from then on, also by the next window of the solution.
#[test]
fn choose_source_when_one_is_named_should_ask_it_alone() {
    // Arrange
    let shell = browsing(ShopHost::default(), "tea");

    // Act
    shell.run("packages.choose-source", &[("source", "lake")]);
    shell.settle();

    // Assert
    assert_eq!((shell.state("/source"), shell.column("name")), ("Lake".into(), vec![json!("Lake.tea"), json!("Common")]));
    shell.run("packages.manage", &[("project", LIBRARY)]);
    assert_eq!(shell.state("/source"), "Lake");
    assert!(failure_of(shell.run("packages.choose-source", &[("source", "Pond")])).contains("switched off"));
    assert!(failure_of(shell.run("packages.choose-source", &[("source", "Sea")])).contains("no source"));
}

/// Covers NUGET-070: a search that nobody needs any more is cancelled at the host.
#[test]
fn search_when_the_text_changes_should_cancel_the_search_before() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost { is_silent_about_searches: true, ..ShopHost::default() }).expect("the shell starts");
    shell.run("packages.show-page", &[("page", "browse")]);
    shell.wait_until(|observed| observed.searches().len() == 2);

    // Act
    shell.run("packages.search", &[("text", "tea")]);

    // Assert
    let cancelled = |observed: &PackagesShell| observed.asked(|message| matches!(message, MessageToHost::CancelRequestNotification(_)).then_some(())).len();
    shell.wait_until(|observed| cancelled(observed) == 2);
}

/// Covers NUGET-065: a text that is too long is refused before anything is asked.
#[test]
fn search_when_the_text_is_too_long_should_refuse_it() {
    // Arrange
    let shell = browsing(ShopHost::default(), "tea");

    // Act
    let outcome = shell.run("packages.search", &[("text", &"a".repeat(1_025))]);

    // Assert
    assert!(failure_of(outcome).contains("1024"));
    assert_eq!(shell.state("/search"), "tea");
}
