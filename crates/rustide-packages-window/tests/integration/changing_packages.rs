//! Behavior tests for installing, updating and uninstalling packages (NUGET-030 to NUGET-036, NUGET-053 to NUGET-058, NUGET-067, NUGET-090, NUGET-091).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{
    PackageChange, PackageFailure, PackageIdentity, PackageLicense, PackageLicenseDemand, PreparePackageChangeOutcome, StillNeededPackage,
};
use rustide_user_interface::{
    CommandDispatcher, MANAGE_PACKAGES, PackageRestoreEnd,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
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

/// Returns a restore that has failed for `reason`.
fn failed(reason: &str) -> PackageRestoreEnd {
    PackageRestoreEnd::Failed { reasons: vec![reason.to_owned()] }
}

/// Returns a host for which Tea.Leaves wants its license accepted.
fn host_with_license() -> ShopHost {
    let license = PackageLicense::Expression { expression: "MIT".to_owned(), address: Some("https://licenses.example/MIT".to_owned()) };
    let package = PackageIdentity { name: "Tea.Leaves".to_owned(), version: "4.0.0".to_owned() };
    let demand = PackageLicenseDemand { package, authors: Some("Leaf Works".to_owned()), license: Some(license) };
    ShopHost {
        change: Some(PreparePackageChangeOutcome::Prepared { effects: Vec::new(), licenses: vec![demand], still_needed: Vec::new() }),
        ..ShopHost::default()
    }
}

/// Returns the open question as `origin` reads it.
fn question(changing: &ChangingShell, origin: CommandOrigin) -> Value {
    changing.shell.state_for(origin, "shell.question")
}

/// Gives the open question the answer `answer` on behalf of `origin`.
fn answer(changing: &ChangingShell, origin: CommandOrigin, answer: &str) -> CommandOutcome {
    let id = question(changing, CommandOrigin::User).get("id").map_or_default(Value::to_string);
    changing.shell.run_for(origin, "window.answer-question", &[("question", &id), ("answer", answer)])
}

/// Covers NUGET-030, NUGET-032, NUGET-053 and NUGET-054: the package is tried out, written beside the others, and restored. Everything else stays.
#[test]
fn install_when_the_package_fits_should_add_its_reference_and_restore() {
    // Arrange
    let changing = ChangingShell::new(ShopHost::default()).expect("the shell starts");
    changing.find_tea();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let outcome = changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "succeeded"), "{message}");
    let alpha = "<PackageReference Include=\"Alpha\" Version=\"1.0.0\" />\r\n";
    let expected = PROJECT_TEXT.replace(alpha, &format!("{alpha}    <PackageReference Include=\"River.tea\" Version=\"1.0.0\" />\r\n"));
    assert_eq!(changing.project_text(), expected);
    let package = PackageIdentity { name: "River.tea".to_owned(), version: "1.0.0".to_owned() };
    assert_eq!(changing.tried_out(), [vec![PackageChange::Install { package }]]);
    assert_eq!(*changing.turns.restored_for.borrow(), [CommandOrigin::User]);
    assert!(changing.turns.is_released(), "nothing else builds any more");
}

/// Covers NUGET-030 and NUGET-031: a selected package gets another version, and Update Checked takes every checked one.
#[test]
fn update_when_another_version_is_chosen_should_write_that_version() {
    for (id, version) in [("packages.update", "1.1.0"), ("packages.update-checked", "1.2.0")] {
        // Arrange
        let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
        changing.shell.run("packages.choose-version", &[("version", "1.1.0")]);
        changing.shell.run("packages.check-all-updates", &[]);
        changing.shell.settle();
        changing.restore_as([PackageRestoreEnd::Succeeded]);

        // Act
        changing.shell.run(id, &[]);
        let (result, message) = changing.wait_for_end();

        // Assert
        assert_eq!(result, "succeeded", "{id}: {message}");
        assert_eq!(changing.project_text(), PROJECT_TEXT.replace("1.0.0", version), "{id}");
    }
}

/// Covers NUGET-071: the buttons in the rows name their package and version, which count and not what is selected.
#[test]
fn change_when_a_package_and_a_version_are_named_should_take_these() {
    // Arrange
    let changing = ChangingShell::new(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.select-package", &[("package", "Gamma")]);
    changing.shell.settle();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let outcome = changing.shell.run("packages.update", &[("package", "alpha"), ("version", "1.1.0")]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "succeeded"), "{message}");
    assert_eq!(changing.project_text(), PROJECT_TEXT.replace("1.0.0", "1.1.0"));
}

/// Covers NUGET-071: a name that the window does not know and a version that is none begin nothing, and neither does a named package without a version.
#[test]
fn change_when_the_named_package_or_version_is_no_good_should_begin_nothing() {
    let cases = [
        ("unknown package", "packages.install", vec![("package", "Not.Listed"), ("version", "1.0.0")]),
        ("no plain version", "packages.update", vec![("package", "Alpha"), ("version", "[1.0,2.0)")]),
        ("no version", "packages.update", vec![("package", "Alpha")]),
        ("unknown package to uninstall", "packages.uninstall", vec![("package", "Not.Listed")]),
    ];
    for (case, id, arguments) in cases {
        // Arrange
        let changing = ChangingShell::new(ShopHost::default()).expect("the shell starts");
        changing.shell.run("packages.select-package", &[("package", "Gamma")]);
        changing.shell.settle();

        // Act
        let outcome = changing.shell.run(id, &arguments);

        // Assert
        let reason = failure_of(outcome);
        assert!(!reason.is_empty(), "case: {case}");
        assert_eq!((changing.shell.state("/isChanging"), changing.tried_out().len()), (false.into(), 0), "case: {case}");
    }
}

/// Covers NUGET-035: a package that another one needs is uninstalled all the same, and whoever needs it is named.
#[test]
fn uninstall_when_others_need_the_package_should_name_them() {
    // Arrange
    let still_needed = vec![StillNeededPackage { name: "Alpha".to_owned(), needed_by: vec!["Beta".to_owned(), "Sample.Other".to_owned()] }];
    let change = Some(PreparePackageChangeOutcome::Prepared { effects: Vec::new(), licenses: Vec::new(), still_needed });
    let changing = ChangingShell::with_alpha_selected(ShopHost { change, ..ShopHost::default() }).expect("the shell starts");
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert!(message.contains("Beta") && message.contains("Sample.Other"), "{message}");
    assert!(!changing.project_text().contains("Alpha"));
}

/// Covers NUGET-092: in a window that has just opened the uninstalling waits until the packages are known, and a package that is not there is told then.
#[test]
fn uninstall_when_the_window_has_just_opened_should_wait_for_the_packages() {
    for (package, is_there) in [("Alpha", true), ("Not.Listed", false)] {
        // Arrange
        let changing = ChangingShell::new(ShopHost::default()).expect("the shell starts");
        let path = changing
            .shell
            .context
            .read(|app| changing.shell.documents.read(app).active().map(|entry| entry.path().to_path_buf()))
            .expect("the window has a tab");
        let closed = changing.shell.context.update(|app| changing.shell.documents.update(app, |well, context| well.close(&path, context)));
        changing.shell.context.run_until_parked();
        // The host has ended with the last window, and the next window starts another one.
        drop(changing.shell.process.borrow_mut().take());
        changing.restore_as([PackageRestoreEnd::Succeeded]);

        // Act
        let project = changing.project_path().to_string_lossy().into_owned();
        let outcome = changing.shell.context.update(|app| {
            CommandDispatcher::run(MANAGE_PACKAGES, &CommandArguments::default().with("project", project), app);
            CommandDispatcher::run(CommandId::new("packages.uninstall"), &CommandArguments::default().with("package", package), app)
        });
        changing.shell.settle();
        changing.wait_for_end();

        // Assert
        assert!(closed.is_ok(), "case: {package}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {package}");
        assert_eq!(changing.project_text().contains("Alpha"), !is_there, "case: {package}");
        assert_eq!(changing.tried_out().len(), usize::from(is_there), "case: {package}");
    }
}

/// Covers NUGET-053: packages that are out of date are restored first. If that fails nothing is tried out.
#[test]
fn change_when_the_packages_are_out_of_date_should_restore_them_first() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.turns.needs_restore.set(true);
    changing.restore_as([failed("NU1101: no such package")]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed");
    assert!(message.contains("NU1101"), "{message}");
    assert_eq!(changing.tried_out(), Vec::<Vec<PackageChange>>::new());
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-053: what does not fit changes nothing, and the reason is said.
#[test]
fn change_when_it_does_not_fit_should_leave_the_project_file_alone() {
    // Arrange
    let failure = PackageFailure::Failed { message: "NU1202: it does not fit net11.0".to_owned() };
    let answers = ShopHost { change: Some(PreparePackageChangeOutcome::Failed { failure }), ..ShopHost::default() };
    let changing = ChangingShell::with_alpha_selected(answers).expect("the shell starts");

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed");
    assert!(message.contains("NU1202"), "{message}");
    assert_eq!(changing.project_text(), PROJECT_TEXT);
    assert!(changing.turns.restored_for.borrow().is_empty());
    let errors = changing.shell.state_for(CommandOrigin::User, "error-list.entries").to_string();
    assert!(errors.contains("NU1202"), "NUGET-031: {errors}");
}

/// Covers NUGET-055: when the restore fails, the file gets its former text back and the packages are restored with that.
#[test]
fn change_when_the_restore_fails_should_take_the_project_file_back() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.restore_as([failed("NU1605: a downgrade"), PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed");
    assert!(message.contains("NU1605"), "{message}");
    assert_eq!(changing.project_text(), PROJECT_TEXT);
    assert_eq!(changing.turns.restored_for.borrow().len(), 2);
}

/// Covers NUGET-055: a file that something else has changed meanwhile is left alone.
#[test]
fn change_when_the_project_file_was_changed_meanwhile_should_leave_it_alone() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.shell.wait_until(|_| changing.turns.is_restoring());
    let other = "<Project Sdk=\"Microsoft.NET.Sdk\" />\n";
    fs::write(changing.project_path(), other).expect("the file can be written");

    // Act
    changing.turns.end_restore(failed("NU1605: a downgrade"));
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((result.as_str(), changing.project_text().as_str()), ("failed", other));
    assert!(message.contains("left alone"), "{message}");
}

/// Covers NUGET-056: before the file is written, cancelling changes nothing.
#[test]
fn cancel_change_when_it_is_being_tried_out_should_change_nothing() {
    // Arrange
    let answers = ShopHost { is_silent_about_changes: true, ..ShopHost::default() };
    let changing = ChangingShell::with_alpha_selected(answers).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.wait_for_step("trying-out");

    // Act
    let outcome = changing.shell.run("packages.cancel-change", &[]);
    let (result, _) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "canceled"));
    assert_eq!(changing.project_text(), PROJECT_TEXT);
    assert!(changing.turns.restored_for.borrow().is_empty());
}

/// Covers NUGET-055 and NUGET-056: during the restore, cancelling takes the file back.
#[test]
fn cancel_change_when_it_is_restored_should_take_the_project_file_back() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.shell.wait_until(|_| changing.turns.is_restoring());
    let text_meanwhile = changing.project_text();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.cancel-change", &[]);
    let (result, _) = changing.wait_for_end();

    // Assert
    assert!(!text_meanwhile.contains("Alpha"));
    assert_eq!((result.as_str(), changing.project_text().as_str()), ("canceled", PROJECT_TEXT));
    assert_eq!(changing.turns.restored_for.borrow().len(), 2);
}

/// Covers NUGET-090: closing the tab cancels a change whose file is not written.
#[test]
fn close_when_a_change_is_being_tried_out_should_cancel_it() {
    // Arrange
    let answers = ShopHost { is_silent_about_changes: true, ..ShopHost::default() };
    let changing = ChangingShell::with_alpha_selected(answers).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.wait_for_step("trying-out");
    let document = changing.shell.state("/document").as_str().unwrap_or_default().to_owned();

    // Act
    let closed = changing.shell.context.update(|app| changing.shell.documents.update(app, |well, context| well.close(document.as_ref(), context)));

    // Assert
    closed.expect("the tab closes");
    changing.shell.wait_until(|_| changing.turns.is_released());
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-055 and NUGET-090: a change whose file is written goes on when the tab is closed, so that the file is taken back when the restore fails.
#[test]
fn close_when_a_change_is_restored_should_carry_it_to_its_end() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.shell.wait_until(|_| changing.turns.is_restoring());
    let document = changing.shell.state("/document").as_str().unwrap_or_default().to_owned();
    let closed = changing.shell.context.update(|app| changing.shell.documents.update(app, |well, context| well.close(document.as_ref(), context)));
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.turns.end_restore(failed("NU1605: a downgrade"));

    // Assert
    closed.expect("the tab closes");
    changing.shell.wait_until(|_| changing.turns.is_released());
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-030, NUGET-058 and NUGET-090: while a change waits or runs the window takes no input, and it can be cancelled.
#[test]
fn commands_when_packages_are_being_changed_should_be_refused() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    let before = changing.shell.run("packages.cancel-change", &[]);
    changing.turns.is_busy.set(true);
    changing.shell.run("packages.uninstall", &[]);

    // Act
    let refused = ["packages.uninstall", "packages.refresh", "packages.toggle-options"].map(|id| changing.shell.run(id, &[]));
    let shown = changing.shell.run("packages.show-rows", &[("first", "0"), ("count", "5")]);

    // Assert
    assert!(!matches!(before, CommandOutcome::Completed), "there was nothing to cancel: {before:?}");
    assert_eq!(changing.shell.state("/change/step"), "waiting");
    assert!(refused.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed)), "{refused:?}");
    assert_eq!(shown, CommandOutcome::Completed);
    changing.shell.run("packages.cancel-change", &[]);
    assert_eq!(changing.wait_for_end().0, "canceled");
}

/// Covers NUGET-036, NUGET-057 and NUGET-090: what cannot be done is refused at once, and the host is not asked.
#[test]
fn change_when_it_cannot_be_done_should_begin_nothing() {
    let cases = [
        ("Sdk.Tools", "packages.uninstall", ".NET SDK"),
        ("Sdk.Tools", "packages.update", ".NET SDK"),
        ("Alpha", "packages.install", "already"),
        ("Alpha", "packages.update", "already"),
        ("Gamma", "packages.uninstall", "does not reference"),
        ("Gamma", "packages.update-checked", "No update"),
    ];
    for (package, id, expected) in cases {
        // Arrange
        let changing = ChangingShell::new(ShopHost::default()).expect("the shell starts");
        changing.shell.run("packages.select-package", &[("package", package)]);
        changing.shell.settle();

        // Act
        let reason = failure_of(changing.shell.run(id, &[]));

        // Assert
        assert!(reason.contains(expected), "{id} of {package}: {reason}");
        assert_eq!((changing.shell.state("/isChanging"), changing.tried_out().len()), (false.into(), 0), "{id} of {package}");
    }
}

/// Covers NUGET-090: a project file with unsaved changes is not written, and neither is one whose packages cannot be restored.
#[test]
fn change_when_the_project_cannot_be_written_or_restored_should_say_so() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.turns.refusal.replace(Some("Restoring is switched off.".to_owned()));
    let switched_off = failure_of(changing.shell.run("packages.uninstall", &[]));
    changing.turns.refusal.take();
    changing.edit_project_file();

    // Act
    let unsaved = failure_of(changing.shell.run("packages.uninstall", &[]));

    // Assert
    assert_eq!(switched_off, "Restoring is switched off.");
    assert!(unsaved.contains("unsaved changes"), "{unsaved}");
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-090: edits that begin while the change is being tried out keep the file from being written.
#[test]
fn change_when_the_project_file_is_edited_meanwhile_should_not_write_it() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(host_with_license()).expect("the shell starts");
    changing.shell.run("packages.uninstall", &[]);
    changing.wait_for_step("asking-about-licenses");
    changing.shell.wait_until(|_| question(&changing, CommandOrigin::User)["id"].is_number());
    changing.edit_project_file();

    // Act
    answer(&changing, CommandOrigin::User, "accept");
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((result.as_str(), changing.project_text().as_str()), ("failed", PROJECT_TEXT));
    assert!(message.contains("unsaved changes"), "{message}");
}

/// Covers NUGET-033: the dialog names the package with its license, and only accepting it changes something.
#[test]
fn change_when_a_license_has_to_be_accepted_should_go_on_only_when_a_person_accepts() {
    for (given, result_expected, is_changed) in [("accept", "succeeded", true), ("decline", "canceled", false)] {
        // Arrange
        let changing = ChangingShell::with_alpha_selected(host_with_license()).expect("the shell starts");
        changing.restore_as([PackageRestoreEnd::Succeeded]);
        changing.shell.run("packages.uninstall", &[]);
        changing.shell.wait_until(|_| question(&changing, CommandOrigin::User)["id"].is_number());
        let asked = question(&changing, CommandOrigin::User);

        // Act
        answer(&changing, CommandOrigin::User, given);
        let (result, message) = changing.wait_for_end();

        // Assert
        assert_eq!((&asked["title"], &asked["items"][0]["text"]), (&"License Acceptance".into(), &"Tea.Leaves".into()), "{given}");
        assert_eq!(asked["items"][1]["text"], "Author(s): Leaf Works", "{given}");
        assert_eq!((&asked["items"][2]["detail"], &asked["items"][2]["link"]), (&"MIT".into(), &"https://licenses.example/MIT".into()), "{given}");
        assert_eq!(result, result_expected, "{given}: {message}");
        assert_eq!(changing.project_text() != PROJECT_TEXT, is_changed, "{given}");
    }
}

/// Covers NUGET-043: an agent cannot accept the license that a person's change asks for, whatever it is allowed.
#[test]
fn answer_when_an_agent_accepts_a_license_should_be_refused() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(host_with_license()).expect("the shell starts");
    changing.shell.allow_agents(&CHANGES);
    changing.shell.run("packages.uninstall", &[]);
    changing.shell.wait_until(|_| question(&changing, CommandOrigin::User)["id"].is_number());

    // Act
    let outcome = answer(&changing, AGENT, "accept");

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(question(&changing, CommandOrigin::User)["id"].is_number(), "the question is gone");
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-043 and NUGET-067: an agent's change ends where a license has to be accepted. The message names the package, and nobody is asked.
#[test]
fn change_when_an_agent_meets_a_license_should_end_with_the_names() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(host_with_license()).expect("the shell starts");
    changing.shell.allow_agents(&CHANGES);

    // Act
    let outcome = changing.shell.run_for(AGENT, "packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "failed"));
    assert!(message.contains("Tea.Leaves 4.0.0"), "{message}");
    assert!(question(&changing, CommandOrigin::User)["id"].is_null());
    assert_eq!(changing.project_text(), PROJECT_TEXT);
}

/// Covers NUGET-043: without one of the two permissions an agent begins no change.
#[test]
fn change_when_an_agent_lacks_a_permission_should_be_refused() {
    for (allowed, missing) in [("Run Programs", ASK_PACKAGE_SOURCES), (ASK_PACKAGE_SOURCES, "Run Programs")] {
        // Arrange
        let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
        changing.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[allowed]);
        });

        // Act
        let outcome = changing.shell.run_for(AGENT, "packages.uninstall", &[]);

        // Assert
        assert!(failure_of(outcome).contains(missing), "with {allowed}");
        assert!(changing.tried_out().is_empty(), "with {allowed}");
    }
}

/// Covers NUGET-055 and NUGET-067: an agent that has lost its permissions while the packages are restored gets the file taken back, and restores nothing more.
#[test]
fn change_when_an_agent_loses_a_permission_should_take_the_project_file_back() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    changing.shell.allow_agents(&CHANGES);
    changing.shell.run_for(AGENT, "packages.uninstall", &[]);
    changing.shell.wait_until(|_| changing.turns.is_restoring());
    changing.shell.context.update(|app| switch_mcp(app, false));

    // Act
    changing.turns.end_restore(failed("NU1605: a downgrade"));
    let (result, _) = changing.wait_for_end();

    // Assert
    assert_eq!((result.as_str(), changing.project_text().as_str()), ("failed", PROJECT_TEXT));
    assert_eq!(*changing.turns.restored_for.borrow(), [AGENT]);
}

/// Covers NUGET-043 and NUGET-091: an agent without Ask Package Sources learns that something changes, but neither from the state nor from the Error List
/// which package a person has found.
#[test]
fn state_when_a_person_installs_a_package_should_not_tell_an_agent_its_name() {
    // Arrange
    let failure = PackageFailure::Failed { message: "NU1202: River.tea does not fit".to_owned() };
    let answers = ShopHost { change: Some(PreparePackageChangeOutcome::Failed { failure }), ..ShopHost::default() };
    let changing = ChangingShell::new(answers).expect("the shell starts");
    changing.find_tea();
    changing.shell.allow_agents(&[]);

    // Act
    changing.shell.run("packages.install", &[]);
    changing.wait_for_end();

    // Assert
    let told = ["packages.window", "error-list.entries", "shell.status-bar"].map(|id| changing.shell.state_for(AGENT, id));
    assert_eq!((&told[0]["isChanging"], &told[0]["change"]), (&false.into(), &Value::Null));
    assert!(told.iter().all(|state| !state.to_string().contains("River.tea")), "{told:?}");
}
