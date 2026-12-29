//! Unit tests for [`ConditionForm`].

use crate::condition_form::ConditionForm;

/// Covers MEMPROF-026: what the dialog says at first is a condition, and only wanted numbers count.
#[test]
fn values_when_a_box_is_not_checked_should_leave_its_number_out() {
    // Arrange
    let mut form = ConditionForm::new(None);
    let at_first = form.values().is_ok();

    // Act
    form.set("minutes", Some("soon"), None).expect("there is this row");
    let unwanted = form.values().is_ok();
    form.set("minutes", None, Some(true)).expect("there is this row");

    // Assert
    assert_eq!((at_first, unwanted, form.values().is_ok()), (true, true, false));
}

/// Covers MEMPROF-026: without any condition there is nothing to start, and other names are refused.
#[test]
fn set_when_nothing_is_wanted_any_more_should_leave_no_condition() {
    let mut form = ConditionForm::new(None);
    assert_eq!((form.set("grown-megabytes", None, Some(false)), form.set("weather", None, None).is_err()), (Ok(()), true));
    form.values().expect_err("there is no condition");
}
