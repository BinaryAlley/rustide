use super::*;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Covers DIAGTOOLS-043, DIAGTOOLS-110, DIAGTOOLS-111: a program that collects all the time costs no more to draw than the width has room for, the memory is
/// limited, and the number of collections is still the right one.
#[test]
fn drawn_when_there_are_very_many_collections_should_be_limited_by_the_width() {
    // Arrange
    let mut marks = CollectionMarks::default();
    (0..200_000).for_each(|number| marks.push(at(f64::from(number) * 10.0), 0));
    let mut view = TimeView::default();
    view.show_whole(at(2_000_000.0));

    // Act
    let drawn = marks.drawn(&view);

    // Assert
    assert!(drawn.len() <= 387 && drawn.len() > 100, "{}", drawn.len());
    assert!(marks.kept() <= CollectionMarks::CAPACITY);
    assert_eq!(marks.count(), 200_000);
}

/// Covers DIAGTOOLS-043: only the collections in the view are drawn, each at its time.
#[test]
fn drawn_when_some_lie_outside_the_view_should_leave_them_out() {
    // Arrange
    let mut marks = CollectionMarks::default();
    for time in [1_000.0, 9_000.0, 500_000.0] {
        marks.push(at(time), 1);
    }

    // Act
    let drawn = marks.drawn(&TimeView::default());

    // Assert
    assert_eq!(drawn.iter().map(|mark| mark.time).collect::<Vec<_>>(), [at(1_000.0), at(9_000.0)]);
}

/// Covers DIAGTOOLS-132: the box tells the collection nearest to the pointer, when one is near enough.
#[test]
fn nearest_when_the_pointer_is_near_a_mark_should_find_it() {
    // Arrange
    let mut marks = CollectionMarks::default();
    marks.push(at(1_000.0), 0);
    marks.push(at(1_100.0), 2);

    // Assert
    assert_eq!(marks.nearest(at(1_080.0), 200.0).map(|mark| mark.generation), Some(2));
    assert_eq!(marks.nearest(at(1_020.0), 200.0).map(|mark| mark.generation), Some(0));
    assert_eq!(marks.nearest(at(5_000.0), 200.0), None);
}

/// Covers MEMPROF-021: how long a collection took is kept.
#[test]
fn push_lasting_when_a_collection_took_long_should_tell_how_long() {
    // Arrange
    let mut marks = CollectionMarks::default();

    // Act
    marks.push_lasting(SessionTime::from_milliseconds(5.0), 2, 40.0);
    marks.push(SessionTime::from_milliseconds(3_000.0), 0);

    // Assert
    let drawn = marks.drawn(&TimeView::default());
    assert_eq!(drawn.iter().map(|mark| mark.took).collect::<Vec<_>>(), [40.0, 0.0]);
}
