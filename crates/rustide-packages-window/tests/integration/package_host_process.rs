//! Behavior tests for the process that the NuGet windows share.

use std::time::Duration;

use rustide_host_protocol::MessageToHost;
use rustide_workspace::fixtures::FakeHostProcess;

use crate::{
    packages_shell::{APP, LIBRARY, PackagesShell},
    shop_host::ShopHost,
};

/// Covers NUGET-046: the host starts with the first window, not before, is shared by the next one, and ends with the last one.
#[test]
fn host_when_windows_open_and_close_should_run_only_as_long_as_one_is_open() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    let is_early = shell.starter.try_next_start().is_some();
    shell.run("packages.manage", &[("project", APP)]);
    shell.settle();

    // Act
    shell.run("packages.manage", &[("project", LIBRARY)]);
    shell.settle();

    // Assert
    assert!(!is_early, "no host starts before it is needed");
    assert!(shell.starter.try_next_start().is_none(), "both windows share one host");
    let paths: Vec<_> = shell.context.read(|app| shell.documents.read(app).documents().iter().map(|entry| entry.path().to_path_buf()).collect());
    for path in paths {
        shell.context.update(|app| shell.documents.update(app, |well, context| well.close(&path, context))).expect("the tab is open");
    }
    shell.context.run_until_parked();
    let mut process = shell.process.borrow_mut();
    assert!(process.as_mut().is_some_and(FakeHostProcess::wait_until_closed), "the host ends with the last window");
}

/// Covers NUGET-046 and NUGET-070: two windows that ask a source the same question share one request.
#[test]
fn host_when_two_windows_ask_the_same_should_be_asked_once() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    let versions = |observed: &PackagesShell| observed.asked(|message| matches!(message, MessageToHost::ListPackageVersionsRequest(_)).then_some(())).len();
    shell.run("packages.select-package", &[("package", "Alpha")]);
    shell.settle();
    let before = versions(&shell);

    // Act
    shell.run("packages.manage", &[("project", LIBRARY)]);
    shell.settle();
    shell.run("packages.select-package", &[("package", "Alpha")]);
    shell.settle();

    // Assert
    assert_eq!((before, versions(&shell)), (2, 2));
    assert_eq!(shell.state("/selected/versionCount"), 3);
}

/// Covers NUGET-046: when the host stops by itself, what was asked has failed and the window says so; Refresh starts a new one.
#[test]
fn host_when_it_stops_by_itself_should_be_started_again_by_the_next_request() {
    // Arrange
    let mut shell = PackagesShell::with_window(ShopHost { is_silent_about_searches: true, ..ShopHost::default() }).expect("the shell starts");
    shell.run("packages.show-page", &[("page", "browse")]);
    shell.wait_until(|observed| observed.searches().len() == 2);

    // Act
    let stopped = shell.process.borrow_mut().take().expect("the host runs");
    stopped.exit();
    shell.wait_until(|observed| observed.state("/isLoading") == false);
    let message = shell.state("/sourceTroubles/0/message");
    shell.answers.is_silent_about_searches = false;
    shell.run("packages.refresh", &[]);
    shell.wait_until(|observed| !observed.column("name").is_empty());

    // Assert
    assert!(message.as_str().is_some_and(|text| text.contains("does not run")), "{message}");
}

/// Covers NUGET-070: a host that says nothing for a minute is ended, and what was asked has failed.
#[test]
fn host_when_it_says_nothing_should_be_ended_after_a_minute() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost { is_silent_about_searches: true, ..ShopHost::default() }).expect("the shell starts");
    shell.run("packages.show-page", &[("page", "browse")]);
    shell.wait_until(|observed| observed.searches().len() == 2);

    // Act
    shell.context.executor().advance_clock(Duration::from_secs(61));
    shell.context.run_until_parked();

    // Assert
    assert!(shell.process.borrow_mut().as_mut().is_some_and(FakeHostProcess::wait_until_closed));
    shell.wait_until(|observed| observed.state("/sourceTroubles/0/message").as_str().is_some_and(|text| text.contains("said nothing")));
}

/// Covers NUGET-046: a host that cannot be started is told in the window, and the next request tries again.
#[test]
fn host_when_it_cannot_start_should_say_so_and_be_tried_again() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    shell.starter.fail_next_starts(1);
    shell.run("packages.manage", &[("project", APP)]);
    shell.wait_until(|observed| observed.state("/message").is_string());

    // Act
    shell.run("packages.refresh", &[]);
    shell.wait_until(|observed| {
        // The second question may have started a host after the first one had failed. It was ended with everything else, and the next one takes its place.
        if let Some(mut next) = observed.starter.try_next_start()
            && next.send_ready().is_ok()
        {
            drop(observed.process.replace(Some(next)));
        }
        !observed.column("name").is_empty()
    });

    // Assert
    assert_eq!(shell.column("name"), ["Alpha", "Sdk.Tools", "Gamma"]);
}
