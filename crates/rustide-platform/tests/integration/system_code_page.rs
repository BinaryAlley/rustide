//! Integration tests for [`rustide_platform::system_code_page`].

use rustide_platform::system_code_page;

/// Covers ENCODING-002: only Windows has a code page, and it always has one.
#[test]
fn system_code_page_when_called_should_give_a_number_on_windows_only() {
    // Act
    let code_page = system_code_page();

    // Assert
    assert_eq!(code_page.is_some_and(|number| number > 0), cfg!(windows), "{code_page:?}");
}
