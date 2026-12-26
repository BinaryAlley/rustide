//! Unit tests for [`KindRow`].

use rustide_host_protocol::{OfferedProjectKind, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionType};

use crate::{fixtures::offered_kind, kind_row::KindRow};

/// Covers NEWPROJ-011, NEWPROJ-012 and NEWPROJ-070: a usual kind has a sentence of ours, a mark and platforms; another one what its author says, in one line.
#[test]
fn new_when_a_kind_is_usual_or_not_should_describe_it() {
    // Arrange
    let usual = offered_kind("console", Some("F#"));
    let unknown = OfferedProjectKind { description: Some(" Water\n\tflows ".to_owned()), ..offered_kind("river", None) };
    let silent = OfferedProjectKind { description: None, ..offered_kind("river", Some("Latin")) };

    // Act
    let [usual, unknown, silent] = [usual, unknown, silent].map(|kind| KindRow::new(&kind));

    // Assert
    assert_eq!((usual.picture, usual.mark), ("console", Some("language-fsharp")));
    assert_eq!(usual.labels().collect::<Vec<_>>(), ["F#", "Linux", "macOS", "Windows", "Common"]);
    assert_ne!(Some(&usual.description), usual.kind.description.as_ref());
    assert_eq!((unknown.picture, unknown.mark, unknown.description.as_str()), ("other", None, "Water flows"));
    assert_eq!(unknown.labels().collect::<Vec<_>>(), ["Common"]);
    assert_eq!((silent.description.as_str(), silent.name.language.as_deref()), ("", Some("Latin")));
}

/// Covers NEWPROJ-035 and NEWPROJ-037: a kind has a third page when it has a framework or an option that the page shows.
#[test]
fn has_options_when_the_page_would_be_empty_should_be_false() {
    // Arrange
    let option = |name: &str, option_type| ProjectKindOption {
        name: name.to_owned(),
        display_name: name.to_owned(),
        description: None,
        option_type,
        default_value: None,
        is_required: false,
        usable_with: None,
    };
    let framework = ProjectKindFramework { value: "net11.0".to_owned(), name: ".NET 11.0".to_owned() };
    let cases = [
        (Vec::new(), Vec::new(), false),
        (vec![framework], Vec::new(), true),
        (Vec::new(), vec![option("Aot", ProjectKindOptionType::YesNo)], true),
        (Vec::new(), vec![option("EnableDocker", ProjectKindOptionType::YesNo), option("Title", ProjectKindOptionType::Text)], false),
    ];
    for (index, (frameworks, options, expected)) in cases.into_iter().enumerate() {
        let editions = vec![ProjectKindEdition { frameworks, options }];
        let row = KindRow::new(&OfferedProjectKind { editions, ..offered_kind("river", None) });

        // Act
        let has_options = row.has_options();

        // Assert
        assert_eq!(has_options, expected, "case: {index}");
    }
}
