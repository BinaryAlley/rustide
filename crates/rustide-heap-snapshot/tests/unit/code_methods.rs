//! Unit tests for [`CodeMethods`].

use crate::code_methods::CodeMethods;

/// Covers MEMPROF-098: an address finds its method whether that is told before or after it, and only inside of its code.
#[test]
fn method_when_the_code_is_told_before_or_after_should_be_the_one_around_the_address() {
    // Arrange
    let mut code = CodeMethods::default();
    let early = [0x0FFF, 0x1000, 0x10FF, 0x1100].map(|address| code.number(address));

    // Act
    code.take_form(7, 0x1000, 0x100);
    let late = [0x1001, 0x1101].map(|address| code.number(address));

    // Assert
    assert_eq!(early.map(|number| code.method(number)), [None, Some(7), Some(7), None]);
    assert_eq!(late.map(|number| code.method(number)), [Some(7), None]);
    assert_eq!(code.number(0x1000), early[1], "an address keeps its number");
}

/// Covers MEMPROF-098: when the memory of code is used again, what was recorded before keeps its method.
#[test]
fn take_form_when_the_memory_is_used_again_should_keep_what_was_recorded() {
    // Arrange
    let mut code = CodeMethods::default();
    code.take_form(1, 0x1000, 0x100);
    let before = code.number(0x1010);

    // Act
    code.take_form(2, 0x0F80, 0x100);
    let after = code.number(0x1010);

    // Assert
    assert_eq!([before, after].map(|number| code.method(number)), [Some(1), Some(2)]);
    assert_eq!(code.form_count(), 1, "the older code is gone");
}

/// Covers MEMPROF-098: an address that no telling of all methods names is given up after the second one, so that the runtime is not asked for ever.
#[test]
fn is_waiting_when_nobody_names_an_address_should_hold_for_two_rounds() {
    // Arrange
    let mut code = CodeMethods::default();
    let number = code.number(0x1000);

    // Act
    let mut waiting = vec![code.is_waiting()];
    for _ in 0..2 {
        code.finish_round();
        waiting.push(code.is_waiting());
    }
    code.take_form(3, 0x1000, 1);

    // Assert
    assert_eq!(waiting, [true, true, false]);
    assert_eq!(code.method(number), Some(3), "a name that comes later still counts");
}

/// Covers MEMPROF-124: code without bytes or at the end of all addresses changes nothing and does not panic.
#[test]
fn take_form_when_the_code_is_impossible_should_not_panic() {
    // Arrange
    let mut code = CodeMethods::default();
    let number = code.number(u64::MAX);

    // Act
    code.take_form(1, 0x1000, 0);
    code.take_form(2, u64::MAX, 10);
    code.take_form(3, u64::MAX - 1, 10);

    // Assert
    assert_eq!(code.form_count(), 1);
    assert_eq!(code.method(number), None);
}
