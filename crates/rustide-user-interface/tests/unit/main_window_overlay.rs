//! Unit tests for the [`MainWindowOverlay`] extension point.

use std::rc::Rc;

use gpui::TestAppContext;

use crate::{
    GroupPlace, MainWindowOverlay, RegistrationError,
    main_window_overlay::{MainWindowOverlays, refresh_main_window_overlays, register_main_window_overlay},
};

/// Returns an overlay with `id` at `place`, which draws nothing.
fn overlay(id: &'static str, place: u32) -> MainWindowOverlay {
    MainWindowOverlay { id, place: GroupPlace::new(place), draw: Rc::new(|_, _| None) }
}

#[test]
fn register_main_window_overlay_when_called_should_keep_the_overlays_in_place_and_id_order() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let result = context.update(|app| {
        register_main_window_overlay(app, overlay("test.second", 200))?;
        register_main_window_overlay(app, overlay("test.first", 100))?;
        register_main_window_overlay(app, overlay("test.third", 100))?;
        Ok::<_, RegistrationError>(())
    });
    let ids = context.read(|app| app.try_global::<MainWindowOverlays>().map(|overlays| overlays.overlays.iter().map(|overlay| overlay.id).collect::<Vec<_>>()));

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(ids, Some(vec!["test.first", "test.third", "test.second"]));
}

#[test]
fn register_main_window_overlay_when_the_id_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register_main_window_overlay(app, overlay("test.taken", 100))).expect("the id is new");

    // Act
    let result = context.update(|app| register_main_window_overlay(app, overlay("test.taken", 200)));
    let places =
        context.read(|app| app.try_global::<MainWindowOverlays>().map(|overlays| overlays.overlays.iter().map(|overlay| overlay.place).collect::<Vec<_>>()));

    // Assert
    assert_eq!(result, Err(RegistrationError::DuplicateOverlay { id: "test.taken" }));
    assert_eq!(places, Some(vec![GroupPlace::new(100)]));
}

#[test]
fn refresh_main_window_overlays_when_called_should_change_the_revision_not_the_overlays() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| register_main_window_overlay(app, overlay("test.first", 100))).expect("the id is new");
    let before = context.read(|app| app.try_global::<MainWindowOverlays>().cloned()).expect("the overlays are registered");

    // Act
    context.update(refresh_main_window_overlays);
    let after = context.read(|app| app.try_global::<MainWindowOverlays>().cloned()).expect("the overlays are registered");

    // Assert
    assert!(after.revision > before.revision);
    let ids: Vec<&str> = after.overlays.iter().map(|overlay| overlay.id).collect();
    assert_eq!(ids, ["test.first"]);
}

#[test]
fn refresh_main_window_overlays_when_nothing_is_registered_should_do_nothing() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    context.update(refresh_main_window_overlays);
    let registered = context.read(|app| app.try_global::<MainWindowOverlays>().is_some());

    // Assert
    assert!(!registered);
}
