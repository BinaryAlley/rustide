//! Unit tests for [`Listing`]: how much of the client's output is read (CONTAINERS-114), and the identifiers of its rows (CONTAINERS-104).

use crate::{
    container_entry::ContainerEntry,
    fixtures::image_line,
    image_entry::ImageEntry,
    listing::{ROW_LIMIT, read_listing, read_listing_with_second_values},
};

/// Covers CONTAINERS-114: nothing behind the first row that is left out is looked at, so a list that breaks there is a list all the same.
#[test]
fn read_listing_when_a_list_breaks_behind_the_rows_that_are_kept_should_keep_them() {
    // Arrange
    let objects: Vec<String> = (0..=ROW_LIMIT).map(|number| format!("{{\"ID\":\"{number:012x}\"}}")).collect();
    let output = format!("[{}, garbage", objects.join(","));

    // Act
    let containers = read_listing_with_second_values(output.as_bytes(), ContainerEntry::from_line).expect("the list can be used");
    let images = read_listing(output.as_bytes(), ImageEntry::from_json).expect("the list can be used");

    // Assert
    assert_eq!((containers.entries.len(), containers.has_more), (ROW_LIMIT, true));
    assert_eq!((images.entries.len(), images.has_more), (ROW_LIMIT, true));
}

/// Covers CONTAINERS-104 and CONTAINERS-121: each row has an identifier that leads back to it and to no other, and it is needed only where the identifier
/// of the image is shared.
#[test]
fn row_id_when_rows_share_an_identifier_should_lead_back_to_each_row() {
    // Arrange
    let output = [image_line("shared", "a", "1"), image_line("shared#2", "b", "1"), image_line("shared", "a", "2"), image_line("alone", "c", "1")].concat();
    let listing = read_listing(output.as_bytes(), ImageEntry::from_json).expect("the lines can be used");

    // Act
    let row_ids: Vec<Option<String>> = (0..5).map(|position| listing.row_id(position)).collect();
    let needed: Vec<Option<String>> = (0..5).map(|position| listing.needed_row_id(position)).collect();

    // Assert
    let expected = [Some("shared#1"), Some("shared#2#1"), Some("shared#2"), Some("alone#1"), None];
    assert_eq!(row_ids.iter().map(Option::as_deref).collect::<Vec<_>>(), expected);
    assert_eq!(needed.iter().map(Option::as_deref).collect::<Vec<_>>(), [Some("shared#1"), None, Some("shared#2"), None, None]);
    let found: Vec<Option<usize>> = row_ids.iter().flatten().map(|row_id| listing.position_of_row(row_id)).collect();
    assert_eq!(found, [Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!(["shared", "shared#3", "shared#", "#1", ""].map(|wrong| listing.position_of_row(wrong)), [None; 5]);
}
