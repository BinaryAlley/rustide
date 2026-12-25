//! Unit tests for [`RootText`].

use super::*;

/// Returns the static field `s_cache`, told with the type `told_type`, beside which `others` more roots hold its object.
fn static_field(told_type: Option<&str>, others: usize) -> RootText {
    let (id, kind) = names(RootKind::StaticField);
    RootText { id, kind, field: Some("s_cache".to_owned()), told_type: told_type.map(str::to_owned), others }
}

/// Covers MEMPROF-058: the drawing tells of a static field what the state does, its name and the type that has it, and the name alone when the runtime did
/// not tell the type.
#[test]
fn shown_when_the_root_is_a_static_field_should_name_it_with_its_type() {
    // Arrange
    let roots = [static_field(Some("Shop.Cache"), 0), static_field(None, 0), static_field(Some("Shop.Cache"), 2)];

    // Act
    let texts = roots.map(|root| root.shown());

    // Assert
    assert_eq!(texts, ["Static field s_cache of Shop.Cache", "Static field s_cache", "Static field s_cache of Shop.Cache and 2 other roots"]);
}
