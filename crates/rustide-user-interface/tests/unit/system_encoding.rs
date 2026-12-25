//! Unit tests for [`SystemEncoding`].

use gpui::TestAppContext;
use rustide_text::{EncodingDetection, TextEncoding};

use crate::{DETECT_UTF8, OpenSolutionSaves, SettingsRegistry, SystemEncoding};

/// Covers ENCODING-002: the option is on by default, and a system that nobody has asked counts as one with UTF-8.
#[test]
fn detection_when_nothing_was_set_should_detect_utf8_on_a_system_with_utf8() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let detection = context.read(SystemEncoding::detection);

    // Assert
    assert_eq!(detection, EncodingDetection::default());
}

/// Covers ENCODING-002, ENCODING-003 and ENCODING-022: every value of the option counts at once, also for changing files on the disk.
#[test]
fn detection_when_the_option_is_switched_should_follow_it() {
    // Arrange
    let context = TestAppContext::single();
    let western = TextEncoding::of_code_page(1252);
    context.update(|app| SystemEncoding::set(app, western));

    for detects_utf8 in [false, true] {
        // Act
        context.update(|app| SettingsRegistry::set(app, &DETECT_UTF8, detects_utf8));

        // Assert
        assert_eq!(context.read(SystemEncoding::detection), EncodingDetection::new(western, detects_utf8));
        assert_eq!(context.update(|app| OpenSolutionSaves::now(app)).detection(), EncodingDetection::new(western, detects_utf8));
    }
}
