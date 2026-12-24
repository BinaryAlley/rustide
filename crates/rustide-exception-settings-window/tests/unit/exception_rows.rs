use super::*;
use crate::{exception_choices::ExceptionChoices, exception_group::RUNTIME_GROUP};

/// Returns the runtime's group with Shop.App.CartException added and checked.
fn groups() -> Vec<ListedGroup> {
    let mut choices = ExceptionChoices::default();
    choices.add(RUNTIME_GROUP, TypeName::parse("Shop.App.CartException").expect("it is a name")).expect("there is room");
    vec![choices.listed(RUNTIME_GROUP)]
}

/// Returns the filter with `search`, which shows only what is checked when `shows_only_enabled`, with the group expanded.
fn expanded(search: &str, shows_only_enabled: bool) -> RowFilter {
    RowFilter { search: search.to_owned(), shows_only_enabled, expanded: [RUNTIME_GROUP.id].into() }
}

/// Returns what each of `rows` says.
fn texts(rows: &ExceptionRows) -> Vec<&str> {
    (0..rows.row_count()).filter_map(|position| rows.row(position)).map(ExceptionRow::text).collect()
}

/// Covers DEBUGRUN-064: a collapsed group is one row; expanded it has the row of the types that are not in the list first and then every type.
#[test]
fn of_when_a_group_is_collapsed_or_expanded_should_show_one_row_or_all() {
    // Arrange
    let (groups, mut numbers) = (groups(), TypeNumbers::default());

    // Act
    let collapsed = ExceptionRows::of(&groups, &RowFilter::default(), &mut numbers);
    let all = ExceptionRows::of(&groups, &expanded("", false), &mut numbers);

    // Assert
    assert_eq!(texts(&collapsed), [".NET Runtime Exceptions"]);
    assert_eq!(texts(&all).get(..3), Some([".NET Runtime Exceptions", "<All types that are not in this list>", "Shop.App.CartException"].as_slice()));
    assert_eq!(all.row_count(), RUNTIME_GROUP.types.len() + 3);
    assert_eq!(all.row(0).map(|row| row.check), Some(CheckState::Mixed));
}

/// Covers DEBUGRUN-064: a search shows the types with the text whatever its capitals, and only what is checked is shown when that is asked for; without any
/// such type the group is gone too.
#[test]
fn of_when_filtered_should_show_only_what_matches() {
    let cases: [(&str, bool, &[&str]); 5] = [
        ("cartexc", false, &[".NET Runtime Exceptions", "Shop.App.CartException"]),
        ("FORMATEXCEPTION", true, &[]),
        ("", true, &[".NET Runtime Exceptions", "Shop.App.CartException"]),
        ("cart", true, &[".NET Runtime Exceptions", "Shop.App.CartException"]),
        ("no such type", false, &[]),
    ];
    for (search, shows_only_enabled, expected) in cases {
        // Act
        let rows = ExceptionRows::of(&groups(), &expanded(search, shows_only_enabled), &mut TypeNumbers::default());

        // Assert
        assert_eq!(texts(&rows), expected, "{search} {shows_only_enabled}");
    }
}

/// Covers DEBUGRUN-064: a type keeps its key when others come and go, so that it stays selected.
#[test]
fn position_when_rows_come_and_go_should_follow_the_type() {
    // Arrange
    let (groups, mut numbers) = (groups(), TypeNumbers::default());
    let all = ExceptionRows::of(&groups, &expanded("", false), &mut numbers);
    let target = ExceptionTarget::Type(RUNTIME_GROUP, TypeName::parse("Shop.App.CartException").expect("it is a name"));
    let key = all.key_of(&target).expect("the type is shown");

    // Act
    let searched = ExceptionRows::of(&groups, &expanded("cart", false), &mut numbers);
    let without = ExceptionRows::of(&groups, &expanded("format", false), &mut numbers);

    // Assert
    assert_eq!((all.position(key), searched.position(key), without.position(key)), (Some(2), Some(1), None));
    assert_eq!(searched.key_at(1), Some(key));
    assert_eq!(searched.row_of(key).map(|row| &row.target), Some(&target));
    assert_eq!((searched.key_at(2), searched.row(2)), (None, None), "past the end there is none");
}
