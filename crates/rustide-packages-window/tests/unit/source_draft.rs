//! Unit tests for [`SourceDraft`].

use rustide_workspace::{ConfiguredSource, MoveDirection, NugetFile, NugetFiles};

use super::SourceDraft;

/// The file of the user, with two sources, of which one has an account in its address, and a mapping.
const USER: &str = concat!(
    r#"<configuration><packageSources><add key="River" value="https://river.invalid/v3" />"#,
    r#"<add key="Lake" value="https://ann:word@lake.invalid/v3" /></packageSources>"#,
    r#"<packageSourceMapping><packageSource key="River"><package pattern="Own.*" /></packageSource></packageSourceMapping></configuration>"#,
);

/// A file for the whole computer.
const COMPUTER: &str = r#"<configuration><packageSources><add key="Company" value="D:\Company" /></packageSources></configuration>"#;

/// Returns a draft with the two files.
fn draft() -> SourceDraft {
    let file = |path: &str, is_machine_wide, text: &str| NugetFile { path: path.into(), is_machine_wide, text: text.to_owned() };
    let files = NugetFiles::new(vec![file("D:/NuGet.Config", false, USER), file("D:/all/Company.Config", true, COMPUTER)]).expect("the files are valid");
    let mut draft = SourceDraft::default();
    draft.take(Ok(files));
    draft
}

/// Returns the names of the sources.
fn names(draft: &SourceDraft) -> Vec<String> {
    draft.sources().into_iter().map(|source| source.name().to_owned()).collect()
}

/// Covers OPTNUGET-010 and OPTNUGET-020: the first source of the user is selected, and an address is shown without its account.
#[test]
fn select_source_when_a_source_is_chosen_should_fill_the_boxes() {
    // Arrange
    let mut draft = draft();
    let at_first = draft.source_texts().0.to_owned();

    // Act
    draft.select_source("Lake").expect("the source is there");

    // Assert
    assert_eq!((at_first.as_str(), draft.source_texts()), ("River", ("Lake", "https://lake.invalid/v3")));
    assert!(draft.can_edit_source() && !draft.has_typed_source());
    draft.select_source("Company").expect("the source is there");
    assert!(!draft.can_edit_source(), "a source of the whole computer can only be switched");
}

/// A way to take over what stands in the boxes.
type Way = fn(&mut SourceDraft) -> Result<(), String>;

/// Covers OPTNUGET-011 and OPTNUGET-014: a new source is in the list once its boxes are taken over, by Update, by selecting another one or by OK.
#[test]
fn begin_source_when_the_boxes_are_filled_should_add_the_source() {
    let ways: [Way; 3] = [SourceDraft::take_source, |draft| draft.select_source("River"), SourceDraft::settle];
    for (number, take) in ways.into_iter().enumerate() {
        // Arrange
        let mut draft = draft();
        draft.begin_source().expect("nothing is wrong");
        draft.type_name("Pond");
        draft.type_address(r"D:\Pond");

        // Act
        let result = take(&mut draft);

        // Assert
        assert_eq!((result, names(&draft)), (Ok(()), ["Company", "River", "Lake", "Pond"].map(str::to_owned).to_vec()), "way: {number}");
    }
}

/// Covers OPTNUGET-011: a new source without an address is given up without a word, and OK then changes nothing.
#[test]
fn settle_when_a_new_source_has_no_address_should_give_it_up() {
    // Arrange
    let mut draft = draft();
    draft.begin_source().expect("nothing is wrong");

    // Act
    let result = draft.settle();

    // Assert
    assert_eq!(result, Ok(()));
    assert!(draft.changed().is_none());
}

/// Covers OPTNUGET-011 and OPTNUGET-015: wrong input stays in its box with what is wrong, and neither OK nor another selection loses it.
#[test]
fn settle_when_the_address_is_wrong_should_keep_the_text() {
    // Arrange
    let mut draft = draft();
    draft.type_address("nowhere");

    // Act
    let results = [draft.settle(), draft.select_source("Lake")];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
    assert_eq!(draft.source_texts(), ("River", "nowhere"));
    assert!(draft.source_message().is_some());
}

/// Covers OPTNUGET-016 to OPTNUGET-018.
#[test]
fn draft_when_sources_are_moved_switched_and_removed_should_follow() {
    // Arrange
    let mut draft = draft();

    // Act
    let could_move = [MoveDirection::Up, MoveDirection::Down].map(|direction| draft.can_move_source(direction));
    draft.move_source(MoveDirection::Down).expect("there is a place");
    let moved = names(&draft);
    draft.switch_source("Company").expect("the source is there");
    let is_on = draft.sources().iter().find(|source| source.name() == "Company").map(ConfiguredSource::is_enabled);
    draft.remove_source().expect("the source can go");

    // Assert
    assert_eq!(could_move, [false, true]);
    assert_eq!(moved, ["Company", "Lake", "River"]);
    assert_eq!(is_on, Some(false));
    assert_eq!((names(&draft), draft.source_texts().0), (vec!["Company".to_owned(), "Lake".to_owned()], "Lake"));
    assert!(draft.changed().is_some());
}

/// Covers OPTNUGET-031 and OPTNUGET-032: a pattern that is there gets just the ticked sources, and patterns go one by one or together.
#[test]
fn draft_when_mappings_are_changed_should_follow() {
    // Arrange
    let mut draft = draft();
    draft.select_mapping("Own.*").expect("the pattern is there");
    let was_ticked = draft.is_ticked("River");

    // Act
    draft.tick("River").expect("the source is there");
    draft.tick("Lake").expect("the source is there");
    draft.take_mapping().expect("the pattern is right");
    let replaced = draft.mappings();
    draft.type_pattern("*");
    let without_source = draft.take_mapping();
    draft.tick("River").expect("the source is there");
    draft.take_mapping().expect("the pattern is right");
    let count = draft.mappings().len();
    draft.remove_mappings().expect("the patterns can go");

    // Assert
    assert!(was_ticked);
    let sources: Vec<&[String]> = replaced.iter().map(|mapping| mapping.sources.as_slice()).collect();
    assert_eq!(sources, [["Lake".to_owned()].as_slice()]);
    assert!(without_source.is_err());
    assert_eq!((count, draft.mappings().len()), (2, 0));
}

/// Covers OPTNUGET-019: without files nothing can be changed, and the reason is there to be shown.
#[test]
fn take_when_the_files_cannot_be_read_should_keep_the_reason() {
    // Arrange
    let mut draft = SourceDraft::default();

    // Act
    draft.take(Err("It is broken.".to_owned()));

    // Assert
    assert_eq!(draft.trouble(), Some("It is broken."));
    assert!(!draft.can_add_source() && !draft.can_edit_source());
    assert!(draft.switch_source("River").is_err());
}
