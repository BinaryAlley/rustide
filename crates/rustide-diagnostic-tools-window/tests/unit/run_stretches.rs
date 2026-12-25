use super::*;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Returns `count` stretches of 100 milliseconds, one after the other, whose events are numbered from 0 on.
fn stretches(count: u32) -> RunStretches {
    let mut stretches = RunStretches::default();
    for number in 0..count {
        let start = f64::from(number) * 100.0;
        stretches.push(RunStretch { span: TimeSpan::new(at(start), at(start + 100.0)), event: u64::from(number), kind: PauseKind::Step, place: None });
    }
    stretches
}

/// Covers DIAGTOOLS-050, DIAGTOOLS-110, DIAGTOOLS-111: very many steps are drawn as no more bars than the width has room for, and only the newest are kept.
#[test]
fn drawn_when_there_are_very_many_stretches_should_be_limited_by_the_width() {
    // Arrange
    let stretches = stretches(50_000);
    let mut view = TimeView::default();
    view.show_whole(at(5_000_000.0));

    // Act
    let drawn = stretches.drawn(&view);

    // Assert
    assert!(!drawn.is_empty() && drawn.len() <= 388, "{}", drawn.len());
    assert!(stretches.kept() <= RunStretches::CAPACITY);
}

/// Covers DIAGTOOLS-051, DIAGTOOLS-052: the bar under the pointer is the one whose stretch has that time.
#[test]
fn at_when_given_a_time_should_find_the_stretch_there() {
    // Arrange
    let stretches = stretches(10);

    // Assert
    assert_eq!(stretches.at(at(250.0)).map(|stretch| stretch.event), Some(2));
    assert_eq!(stretches.at(at(0.0)).map(|stretch| stretch.event), Some(0));
    assert_eq!(stretches.at(at(1_001.0)).map(|stretch| stretch.event), None);
    assert_eq!(stretches.of_event(7).map(|stretch| stretch.span.start()), Some(at(700.0)));
    assert_eq!(stretches.of_event(70).map(|stretch| stretch.event), None);
}
