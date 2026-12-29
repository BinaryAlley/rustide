//! Integration tests for what a change of packages needs from the shell: [`PackageTurns`] and [`SolutionService::change_packages`] (NUGET-053, NUGET-058).

use std::{path::PathBuf, rc::Rc};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Task, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{
    LanguageHost, PackageRestoreEnd, PackageTurn, PackageTurns, SolutionService, fixtures::expect_other_threads, package_turns, set_package_turns,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeLanguageHost, SampleSolutionFolder},
};

/// A feature that restores nothing.
struct NoTurns;

impl PackageTurns for NoTurns {
    fn check(&self, _app: &App) -> Result<(), String> {
        Err("nothing is restored".to_owned())
    }

    fn take_turn(&self, _app: &mut App) -> Receiver<PackageTurn> {
        async_channel::bounded(1).1
    }

    fn needs_restore(&self, _app: &mut App) -> Task<bool> {
        Task::ready(false)
    }

    fn restore(&self, _origin: CommandOrigin, _app: &mut App) -> Result<Receiver<PackageRestoreEnd>, String> {
        Err("nothing is restored".to_owned())
    }

    fn cancel_restore(&self, _app: &mut App) {}
}

/// Covers NUGET-058: a turn ends when it is dropped.
#[test]
fn new_when_the_turn_is_dropped_should_release_it() {
    // Arrange
    let (turn, released) = PackageTurn::new();
    let is_kept = !released.is_closed();

    // Act
    drop(turn);

    // Assert
    assert!(is_kept && released.is_closed());
}

/// Covers NUGET-053: whoever changes packages gets the feature that restores, or nothing without it.
#[test]
fn package_turns_when_a_feature_restores_should_return_it() {
    // Arrange
    let context = TestAppContext::single();
    let is_missing = context.read(|app| package_turns(app).is_none());

    // Act
    context.update(|app| set_package_turns(app, Rc::new(NoTurns)));

    // Assert
    assert!(is_missing);
    assert!(context.read(|app| package_turns(app).is_some_and(|turns| turns.check(app).is_err())));
}

/// Covers NUGET-053: a project whose packages have changed is read again. One that is not in the solution is not.
#[test]
fn change_packages_when_the_project_is_open_should_read_it_again() {
    // Arrange
    let mut context = TestAppContext::single();
    expect_other_threads(&context);
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let load = files.load();
    service.update(&mut context, |opened, service_context| opened.open_load(load, service_context));
    files.finish_everything();
    context.run_until_parked();

    // Act
    let unknown = service.update(&mut context, |opened, service_context| opened.change_packages(&files.project_path("Nowhere"), service_context));
    let is_reading_unknown = context.read(|app| service.read(app).is_reading_projects());
    let known = service.update(&mut context, |opened, service_context| opened.change_packages(&files.project_path("Sample.Library"), service_context));

    // Assert
    assert_eq!((unknown, is_reading_unknown), (false, false));
    assert!(known && context.read(|app| service.read(app).is_reading_projects()));
}
