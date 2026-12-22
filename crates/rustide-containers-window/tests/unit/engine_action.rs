//! Unit tests for [`EngineAction`] (CONTAINERS-061 to CONTAINERS-071).

use std::time::Duration;

use crate::{EngineLimits, engine_action::EngineAction, error::EngineError, fixtures::container_id, list_tab::ListTab};

/// Returns one action of each kind, on the container `id`.
fn actions(id: &str) -> [EngineAction; 7] {
    let (id, name) = (Some(id.to_owned()), "builder".to_owned());
    [
        EngineAction::Start { id: id.clone(), name: name.clone() },
        EngineAction::Stop { id: id.clone(), name: name.clone() },
        EngineAction::Remove { id: id.clone(), name: name.clone(), is_running: false },
        EngineAction::Remove { id, name, is_running: true },
        EngineAction::RemoveImage { passable_name: Some("sample/web-shop:1.0".to_owned()), name: "sample/web-shop:1.0".to_owned() },
        EngineAction::PruneContainers,
        EngineAction::PruneImages,
    ]
}

/// Covers CONTAINERS-061 to CONTAINERS-066 and CONTAINERS-106.
#[test]
fn arguments_when_what_the_action_names_passes_should_be_the_command_line_of_the_action() {
    // Arrange
    let id = container_id('c');

    // Act
    let made = actions(&id).map(|action| action.arguments().map(|words| words.join(" ")));

    // Assert
    let expected = [
        format!("container start {id}"),
        format!("container stop {id}"),
        format!("container rm {id}"),
        format!("container rm --force {id}"),
        "image rm sample/web-shop:1.0".to_owned(),
        "container prune --force".to_owned(),
        "image prune --force".to_owned(),
    ];
    assert_eq!(made, expected.map(Ok));
}

/// Covers CONTAINERS-105 and CONTAINERS-119: an action on something whose name Rustide does not hand on has no command line.
#[test]
fn arguments_when_the_list_gave_nothing_that_can_be_handed_on_should_refuse() {
    // Arrange
    let name = "builder".to_owned();
    let unnamed = [
        EngineAction::Start { id: None, name: name.clone() },
        EngineAction::Stop { id: None, name: name.clone() },
        EngineAction::Remove { id: None, name: name.clone(), is_running: true },
        EngineAction::RemoveImage { passable_name: None, name },
        EngineAction::Start { id: Some("--all".to_owned()), name: "--all".to_owned() },
    ];

    for action in unnamed {
        // Act
        let made = action.arguments();

        // Assert
        assert_eq!(made, Err(EngineError::RefusedName), "{action:?}");
    }
}

/// Covers CONTAINERS-070 and CONTAINERS-120: the state names an action by its command, and by what it acts on.
#[test]
fn command_and_target_when_asked_should_name_the_command_and_what_it_acts_on() {
    // Arrange
    let id = container_id('c');

    // Act
    let named = actions(&id).map(|action| (action.command().as_str(), action.target().to_owned()));

    // Assert
    let expected = [
        ("containers.start", "builder"),
        ("containers.stop", "builder"),
        ("containers.remove", "builder"),
        ("containers.remove", "builder"),
        ("containers.remove-image", "sample/web-shop:1.0"),
        ("containers.prune", ""),
        ("containers.prune-images", ""),
    ];
    assert_eq!(named, expected.map(|(command, target)| (command, target.to_owned())));
}

/// Covers CONTAINERS-012 and CONTAINERS-110: an action names the list to read again, and pruning may take longer than the others.
#[test]
fn list_and_time_limit_when_asked_should_fit_the_kind_of_the_action() {
    // Arrange
    let limits = EngineLimits { action_time: Duration::from_secs(3), prune_time: Duration::from_secs(9), ..EngineLimits::default() };
    let id = container_id('c');

    // Act
    let fitted = actions(&id).map(|action| (action.list(), action.time_limit(&limits).as_secs()));

    // Assert
    let expected = [
        (ListTab::Containers, 3),
        (ListTab::Containers, 3),
        (ListTab::Containers, 3),
        (ListTab::Containers, 3),
        (ListTab::Images, 3),
        (ListTab::Containers, 9),
        (ListTab::Images, 9),
    ];
    assert_eq!(fitted, expected);
}

/// Covers CONTAINERS-070 and CONTAINERS-071.
#[test]
fn texts_when_asked_should_say_what_runs_what_was_done_and_what_failed() {
    // Arrange
    let id = container_id('c');

    // Act
    let said = actions(&id).map(|action| (action.running_text(), action.done_text(), action.failed_text()));

    // Assert
    let expected = [
        ("Starting builder...", "Started builder.", "Could not start builder."),
        ("Stopping builder...", "Stopped builder.", "Could not stop builder."),
        ("Removing builder...", "Removed builder.", "Could not remove builder."),
        ("Removing builder...", "Removed builder.", "Could not remove builder."),
        ("Removing sample/web-shop:1.0...", "Removed sample/web-shop:1.0.", "Could not remove sample/web-shop:1.0."),
        ("Removing the stopped containers...", "Removed the stopped containers.", "Could not remove the stopped containers."),
        ("Removing the unused images...", "Removed the unused images.", "Could not remove the unused images."),
    ];
    assert_eq!(said, expected.map(|(running, done, failed)| (running.to_owned(), done.to_owned(), failed.to_owned())));
}
