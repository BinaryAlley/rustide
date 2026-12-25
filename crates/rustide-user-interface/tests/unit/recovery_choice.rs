//! Unit tests for [`super::RecoveryChoice`] (RECOVER-041, RECOVER-045).

use rustide_workspace::fixtures::RecoveryFolder;

use super::*;
use crate::offered_copy::CopyRemark;

/// Returns copies with the given remarks, the first one the newest, all of files of their own.
fn copies(remarks: &[CopyRemark]) -> Vec<OfferedCopy> {
    let folder = RecoveryFolder::new();
    folder.leave(&vec!["text"; remarks.len()]);
    let left = folder.find();
    let offered = left.copies().iter().map(|copy| OfferedCopy { destination: None, ..OfferedCopy::of(copy, None) });
    let mut sorted: Vec<OfferedCopy> = offered.collect();
    sorted.sort_by_key(|copy| Reverse(copy.written_at));
    sorted.into_iter().zip(remarks).map(|(copy, remark)| OfferedCopy { remark: *remark, ..copy }).collect()
}

#[test]
fn toggle_when_a_copy_cannot_be_used_should_say_why_and_change_nothing() {
    for (remark, reason) in [(CopyRemark::Damaged, "damaged"), (CopyRemark::Newer, "from a newer Rustide"), (CopyRemark::UnreadableCopy, "cannot be read")] {
        // Arrange
        let offered = copies(&[CopyRemark::Nothing, remark]);
        let ids: Vec<LeftCopyId> = offered.iter().map(|copy| copy.id).collect();
        let mut choice = RecoveryChoice::new(offered, false);

        // Act
        let results: Vec<Result<(), String>> = ids.iter().map(|id| choice.toggle(*id)).collect();

        // Assert
        let [Ok(()), Err(message)] = results.as_slice() else { panic!("only the first can be ticked: {results:?}") };
        assert!(message.ends_with(&format!("{reason}.")), "message: {message}");
        assert_eq!(ids.iter().map(|id| choice.rows.is_ticked(*id)).collect::<Vec<_>>(), [false, false], "the first tick is gone, and the other never was");
    }
}

/// Covers RECOVER-045: with several solutions it is the one of the newest copy that can be recovered, and none while one is open.
#[test]
fn new_when_the_copies_are_of_several_solutions_should_offer_that_of_the_newest_good_one() {
    // Arrange
    let mut offered = copies(&[CopyRemark::Damaged, CopyRemark::Nothing, CopyRemark::Changed]);
    for (copy, name) in offered.iter_mut().zip(["Damaged.slnx", "Newest.slnx", "Oldest.slnx"]) {
        if let Some(document) = &mut copy.document {
            document.solution = Some(PathBuf::from(name));
        }
    }

    // Act
    let choices = [false, true].map(|has_solution| RecoveryChoice::new(offered.clone(), has_solution).solution);

    // Assert
    assert_eq!(choices, [Some(OfferedSolution { path: PathBuf::from("Newest.slnx"), is_ticked: true }), None]);
}

/// Covers the edge case of names with control characters (QUESTION-068): they cannot disguise what a row is about.
#[test]
fn name_when_it_has_control_characters_should_replace_them() {
    // Arrange
    let mut offered = copies(&[CopyRemark::Nothing]);
    let copy = offered.first_mut().expect("there is a copy");
    let document = copy.document.as_mut().expect("the copy says what it is of");
    document.name = "harmless\n\u{202e}name.txt".to_owned();
    document.path = Some(PathBuf::from("folder\u{7}bell").join("name.txt"));

    // Act
    let shown = [copy.name(), copy.folder()];

    // Assert
    assert_eq!(shown.map(|text| text.to_string()), ["harmless\u{fffd}\u{fffd}name.txt", "folder\u{fffd}bell"]);
}
