//! Unit tests for the text below the list of [`super::RecoveryDialog`] (RECOVER-040). What the dialog does is tested in the integration tests.

use gpui::TestAppContext;

use super::note;
use crate::{
    SettingsRegistry,
    number_within::NumberWithin,
    recovery_settings::{DAYS_KEPT, register_recovery_settings},
};

/// Covers RECOVER-040 with OPTENV-003: the note says for how many days copies are kept, as the user has set it.
#[test]
fn note_when_the_user_sets_the_days_should_name_them() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_recovery_settings).expect("the settings are new");
    let at_first = context.read(note);

    // Act
    let after = [1, 2, 365].map(|days| {
        context.update(|app| SettingsRegistry::set(app, &DAYS_KEPT, NumberWithin::nearest(days)));
        context.read(note)
    });

    // Assert
    let expected = |days: &str| format!("Nothing on the disk is changed. What you do not recover is kept for {days}: File > Recover Unsaved Work.");
    assert_eq!(at_first, expected("7 days"));
    assert_eq!(after, ["1 day", "2 days", "365 days"].map(expected));
}
