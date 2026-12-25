use super::*;

/// The sizes of the drawings in these tests.
const SIZES: PictureSizes = PictureSizes { box_width: 100.0, box_height: 20.0, gap: 10.0 };

/// Returns the boxes among what is in the picture between the heights `visible`, by their names.
fn names(picture: &HoldingPicture, visible: Range<f32>) -> Vec<String> {
    let name = |placed: PlacedItem| match placed.item {
        PictureItem::Object(place) => place.text(),
        PictureItem::LeftOut(stretch, count) => format!("{} without {count}", stretch.text()),
        PictureItem::Root(place) => format!("root {place}"),
    };
    picture.items_in(&visible).into_iter().map(name).collect()
}

/// Covers MEMPROF-056: the shared stretch stands above the ways, which stand side by side, and each ends with its root.
#[test]
fn items_in_when_there_are_ways_should_place_them_below_the_shared_stretch() {
    // Arrange
    let picture = HoldingPicture::new(StretchParts::new(1, 0), vec![StretchParts::new(0, 0), StretchParts::new(2, 0)], SIZES);

    // Act
    let items = picture.items_in(&(0.0..picture.height()));

    // Assert
    assert_eq!(names(&picture, 0.0..picture.height()), ["shared-0", "root 0", "way-2-0", "way-2-1", "root 1"]);
    let [shared, first_root, first, second, root] = items.as_slice() else { return assert_eq!(items.len(), 5) };
    assert!(shared.top < picture.branch_top() && picture.branch_top() < first.top, "{items:?}");
    assert!(first_root.left < shared.left && shared.left < first.left, "{items:?}");
    assert!(first.top < second.top && second.top < root.top && root.top < picture.height(), "{items:?}");
    assert_eq!(items.iter().map(|placed| placed.has_arrow).collect::<Vec<_>>(), [false, false, false, true, true]);
}

/// Covers the edge case of a path through thousands of objects: both ends are shown, and a row between them that stands for the others.
#[test]
fn items_in_when_a_stretch_is_long_should_show_its_ends() {
    // Arrange
    let whole = StretchParts::new(40, 0);
    let shortened = StretchParts::new(41, 0);
    let opened = StretchParts::new(2_000, 1_000);

    // Act
    let picture = HoldingPicture::new(shortened, vec![StretchParts::new(0, 0)], SIZES);
    let shown = names(&picture, 0.0..picture.height());

    // Assert
    assert_eq!([whole.left_out, shortened.left_out, opened.left_out, StretchParts::new(2_000, usize::MAX).left_out], [0, 1, 960, 0]);
    let around: Vec<&str> = shown.iter().skip(19).take(3).map(String::as_str).collect();
    assert_eq!((shown.len(), around), (42, vec!["shared-19", "shared without 1", "shared-21"]));
    assert_eq!(shown.get(40).map(String::as_str), Some("shared-40"));
}

/// Returns what the arrow keys `directions` select one after the other from `start` on. One that goes nowhere leaves it.
fn walk(picture: &HoldingPicture, start: HoldingSpot, directions: &[HoldingDirection]) -> Vec<String> {
    let mut spot = start;
    let steps = directions.iter().map(|direction| {
        spot = picture.next(spot, *direction).unwrap_or(spot);
        spot.text()
    });
    steps.collect()
}

/// Covers MEMPROF-069: from the shared stretch the nearest way that has a box is reached, of two equally near ones the left one, and ways without a box in the
/// row are passed over.
#[test]
fn next_when_ways_have_different_lengths_should_pass_over_those_without_a_box() {
    // Arrange
    let ways = [0, 3, 0, 1, 3].map(|count| StretchParts::new(count, 0)).to_vec();
    let picture = HoldingPicture::new(StretchParts::new(1, 0), ways, SIZES);
    let without_boxes = HoldingPicture::new(StretchParts::new(1, 0), vec![StretchParts::new(0, 0)], SIZES);
    let subject = HoldingSpot::Object(HoldingBox::SUBJECT);
    let (up, down, left, right) = (HoldingDirection::Up, HoldingDirection::Down, HoldingDirection::Left, HoldingDirection::Right);

    // Act
    let walked = walk(&picture, subject, &[left, down, left, right, right, left, left, down, right, right, up, up, up]);

    // Assert
    let expected =
        ["shared-0", "way-2-0", "way-2-0", "way-4-0", "way-5-0", "way-4-0", "way-2-0", "way-2-1", "way-5-1", "way-5-1", "way-5-0", "shared-0", "shared-0"];
    assert_eq!(walked, expected);
    assert_eq!([up, down, left, right].map(|direction| without_boxes.next(subject, direction)), [None; 4]);
}

/// Covers MEMPROF-069 and the edge case of a path through thousands of objects: the row between the ends is one step, also from an object that is in its place,
/// and each spot is where it is drawn.
#[test]
fn next_when_objects_are_left_out_should_stop_at_the_row_in_their_place() {
    // Arrange
    let picture = HoldingPicture::new(StretchParts::new(2_000, 0), vec![StretchParts::new(0, 0)], SIZES);
    let object = |place| HoldingSpot::Object(HoldingBox { stretch: HoldingStretch::Shared, place });

    // Act
    let walked = walk(&picture, object(19), &[HoldingDirection::Down, HoldingDirection::Down, HoldingDirection::Up, HoldingDirection::Up]);

    // Assert
    assert_eq!(walked, ["shared-left-out", "shared-1980", "shared-left-out", "shared-19"]);
    assert_eq!(picture.next(object(700), HoldingDirection::Up), Some(object(19)));
    let drawn: Vec<(f32, f32)> = picture.items_in(&(0.0..picture.shared_bottom())).iter().map(|placed| (placed.left, placed.top)).collect();
    let spots = [(object(0), 0), (HoldingSpot::LeftOut(HoldingStretch::Shared), 20), (object(1_980), 21), (object(1_999), 40)];
    for (spot, row) in spots {
        assert_eq!(picture.corner_of(spot), drawn.get(row).copied(), "{spot:?}");
    }
}

/// Covers MEMPROF-131: however long the paths are, only what is in sight is worked out.
#[test]
fn items_in_when_a_part_is_in_sight_should_return_that_part_alone() {
    // Arrange
    let picture = HoldingPicture::new(StretchParts::new(100_000, 100_000), vec![StretchParts::new(3, 0)], SIZES);

    // Act
    let shown = names(&picture, 3_000.0..3_050.0);

    // Assert
    assert_eq!(shown, ["shared-100", "shared-101"]);
    assert_eq!(names(&picture, picture.height() + 100.0..picture.height() + 200.0), Vec::<String>::new());
}
