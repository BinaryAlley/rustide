//! Unit tests for choosing the editor font.

use crate::editor_font::choose_family;

#[test]
fn choose_family_when_fonts_are_installed_or_missing_should_pick_the_best_present() {
    // Arrange
    let installed = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let cases = [
        (installed(&["Arial", "cascadia mono"]), "Cascadia Mono"),
        (installed(&["Arial", "DejaVu Sans Mono", "Consolas"]), "Consolas"),
        (installed(&["Arial", "Liberation Mono"]), "Liberation Mono"),
        (installed(&["Arial"]), "Cascadia Mono"),
    ];

    for (fonts, expected) in cases {
        // Act
        let family = choose_family("Cascadia Mono", &["Consolas", "DejaVu Sans Mono"], &fonts);

        // Assert
        assert_eq!(family, expected, "installed: {fonts:?}");
    }
}
