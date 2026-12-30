//! Behavior tests for the preview of a change of packages (NUGET-034, NUGET-043, NUGET-091).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{PackageEffect, PackageIdentity, PackageLicenseDemand, PreparePackageChangeOutcome};
use rustide_user_interface::PackageRestoreEnd;
use serde_json::Value;

use crate::{
    changing_shell::{ChangingShell, PROJECT_TEXT},
    packages_shell::{ASK_PACKAGE_SOURCES, failure_of},
    shop_host::ShopHost,
};

/// The agent of the tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The permissions that a change needs.
const CHANGES: [&str; 2] = ["Run Programs", ASK_PACKAGE_SOURCES];

/// Returns a host for which uninstalling Alpha takes Beta along. The package Tea.Leaves wants its license accepted if `has_license`.
fn host(has_license: bool) -> ShopHost {
    let frameworks = vec!["net11.0".to_owned()];
    let effect =
        |name: &str| PackageEffect { name: name.to_owned(), version_before: Some("1.0.0".to_owned()), version_after: None, frameworks: frameworks.clone() };
    let package = PackageIdentity { name: "Tea.Leaves".to_owned(), version: "4.0.0".to_owned() };
    let demand = PackageLicenseDemand { package, authors: None, license: None };
    let licenses = if has_license { vec![demand] } else { Vec::new() };
    let change = PreparePackageChangeOutcome::Prepared { effects: vec![effect("Beta"), effect("Alpha")], licenses, still_needed: Vec::new() };
    ShopHost { change: Some(change), ..ShopHost::default() }
}

/// Returns the shell with the preview switched on and Alpha selected.
///
/// # Panics
///
/// Panics when the shell cannot be started, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that does not start must fail the test that needs it")]
fn previewing(answers: ShopHost) -> ChangingShell {
    let changing = ChangingShell::with_alpha_selected(answers).expect("the shell starts");
    changing.shell.run("packages.toggle-preview", &[]);
    changing
}

/// Returns the open question as `origin` reads it.
fn question(changing: &ChangingShell, origin: CommandOrigin) -> Value {
    changing.shell.state_for(origin, "shell.question")
}

/// Waits until the question `kind` is open.
fn wait_for_question(changing: &ChangingShell, kind: &str) {
    changing.shell.wait_until(|_| question(changing, CommandOrigin::User).get("kind") == Some(&kind.into()));
}

/// Gives the open question the answer `answer` on behalf of `origin`.
fn answer(changing: &ChangingShell, origin: CommandOrigin, answer: &str) -> CommandOutcome {
    let id = question(changing, CommandOrigin::User).get("id").map_or_default(Value::to_string);
    changing.shell.run_for(origin, "window.answer-question", &[("question", &id), ("answer", answer)])
}

/// Returns the texts of the lines in `asked`.
fn lines(asked: &Value) -> Vec<&str> {
    asked.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| item.get("text")?.as_str()).collect()
}

/// Covers NUGET-034 and NUGET-091: the preview lists what changes, and only Apply changes something.
#[test]
fn change_when_the_preview_is_on_should_go_on_only_after_apply() {
    for (given, expected, is_changed) in [("apply", "succeeded", true), ("cancel", "canceled", false)] {
        // Arrange
        let changing = previewing(host(false));
        changing.restore_as([PackageRestoreEnd::Succeeded]);
        changing.shell.run("packages.uninstall", &[]);
        wait_for_question(&changing, "packages.preview-changes");
        let (asked, step) = (question(&changing, CommandOrigin::User), changing.shell.state("/change/step"));
        let text_meanwhile = changing.project_text();

        // Act
        answer(&changing, CommandOrigin::User, given);
        let (result, message) = changing.wait_for_end();

        // Assert
        assert_eq!(step, "previewing", "{given}");
        assert_eq!(asked["title"], "Preview Changes", "{given}");
        assert_eq!(lines(&asked), ["Sample.Library", "Uninstalling:", "Alpha.1.0.0", "Beta.1.0.0"], "{given}");
        assert_eq!((result.as_str(), text_meanwhile.as_str()), (expected, PROJECT_TEXT), "{given}: {message}");
        assert_eq!(changing.project_text() != PROJECT_TEXT, is_changed, "{given}");
    }
}

/// Covers NUGET-034: the preview is off by default, and then nobody is asked.
#[test]
fn change_when_the_preview_is_off_should_ask_nothing() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(host(false)).expect("the shell starts");
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert!(question(&changing, CommandOrigin::User)["id"].is_null());
}

/// Covers NUGET-034: the check box switches the preview off at once, whichever answer follows, and on again.
#[test]
fn toggle_preview_when_the_preview_is_open_should_count_for_the_next_change() {
    // Arrange
    let changing = previewing(host(false));
    changing.shell.run("packages.uninstall", &[]);
    wait_for_question(&changing, "packages.preview-changes");
    let is_ticked = || question(&changing, CommandOrigin::User)["checkBox"]["isChecked"].clone();
    let at_first = is_ticked();

    // Act
    let outcome = changing.shell.run("packages.toggle-preview", &[]);
    let ticked = is_ticked();
    answer(&changing, CommandOrigin::User, "cancel");
    changing.wait_for_end();
    changing.restore_as([PackageRestoreEnd::Succeeded]);
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((at_first, outcome, ticked), (false.into(), CommandOutcome::Completed, true.into()));
    assert_eq!(result, "succeeded", "the second change was previewed: {message}");
}

/// Covers NUGET-034 and NUGET-053: the preview comes before the licenses.
#[test]
fn change_when_a_license_has_to_be_accepted_should_show_the_preview_first() {
    // Arrange
    let changing = previewing(host(true));
    changing.shell.run("packages.uninstall", &[]);
    wait_for_question(&changing, "packages.preview-changes");

    // Act
    answer(&changing, CommandOrigin::User, "apply");
    wait_for_question(&changing, "packages.accept-licenses");
    let step = changing.shell.state("/change/step");
    answer(&changing, CommandOrigin::User, "decline");
    let (result, _) = changing.wait_for_end();

    // Assert
    assert_eq!((step, result.as_str()), ("asking-about-licenses".into(), "canceled"));
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-056: cancelling the change takes the preview away and changes nothing.
#[test]
fn cancel_change_when_the_preview_is_open_should_close_it() {
    // Arrange
    let changing = previewing(host(false));
    changing.shell.run("packages.uninstall", &[]);
    wait_for_question(&changing, "packages.preview-changes");

    // Act
    changing.shell.run("packages.cancel-change", &[]);
    let (result, _) = changing.wait_for_end();

    // Assert
    assert_eq!((result.as_str(), changing.project_text().as_str()), ("canceled", PROJECT_TEXT));
    assert!(question(&changing, CommandOrigin::User)["id"].is_null());
}

/// Covers NUGET-034 and NUGET-043: an agent answers the preview of its change with the permissions of a change, and without them it neither does that nor reads
/// the packages in it.
#[test]
fn answer_when_an_agent_applies_the_preview_should_need_the_permissions_of_a_change() {
    // Arrange
    let changing = previewing(host(false));
    changing.shell.allow_agents(&CHANGES);
    changing.shell.run_for(AGENT, "packages.uninstall", &[]);
    wait_for_question(&changing, "packages.preview-changes");
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let outcome = answer(&changing, AGENT, "apply");
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "succeeded"), "{message}");
}

/// Covers NUGET-034 and NUGET-043: an agent without permissions can neither apply a person's preview nor read the names in it.
#[test]
fn answer_when_an_agent_has_no_permission_should_be_refused() {
    // Arrange
    let changing = previewing(host(false));
    changing.shell.allow_agents(&[]);
    changing.shell.run("packages.uninstall", &[]);
    wait_for_question(&changing, "packages.preview-changes");

    // Act
    let outcome = answer(&changing, AGENT, "apply");
    let told = question(&changing, AGENT).to_string();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(!told.contains("Alpha") && !told.contains("Beta"), "{told}");
    assert_eq!((question(&changing, CommandOrigin::User)["id"].is_number(), changing.project_text().as_str()), (true, PROJECT_TEXT));
}

/// Covers NUGET-034 and NUGET-071: an agent cannot switch the preview off without the permissions of a change.
#[test]
fn toggle_preview_when_an_agent_lacks_a_permission_should_be_refused() {
    // Arrange
    let changing = previewing(host(false));
    changing.shell.allow_agents(&["Run Programs"]);

    // Act
    let outcome = changing.shell.run_for(AGENT, "packages.toggle-preview", &[]);

    // Assert
    assert!(failure_of(outcome).contains(ASK_PACKAGE_SOURCES));
}
