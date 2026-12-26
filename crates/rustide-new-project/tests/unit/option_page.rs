//! Unit tests for [`OptionPage`] and [`OptionRow`].

use std::path::PathBuf;

use rustide_host_protocol::{
    ChosenProjectOption, OfferedProjectKind, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionChoice, ProjectKindOptionType,
    ProjectKindOptionUse, ProjectMessageLimits,
};

use crate::{
    fixtures::offered_kind,
    kind_row::KindRow,
    option_page::{OptionPage, OptionRow},
    remembered_options::RememberedOptions,
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// Returns an option called `name` that is `option_type`, with `default_value`.
fn option(name: &str, option_type: ProjectKindOptionType, default_value: Option<&str>) -> ProjectKindOption {
    ProjectKindOption {
        name: name.to_owned(),
        display_name: format!("The {name}"),
        description: None,
        option_type,
        default_value: default_value.map(str::to_owned),
        is_required: false,
        usable_with: None,
    }
}

/// Returns a choice among `values`, the first of which is its default.
fn choice(name: &str, values: &[&str]) -> ProjectKindOption {
    let choice = |value: &&str| ProjectKindOptionChoice { value: (*value).to_owned(), display_name: format!("Display {value}"), description: None };
    option(name, ProjectKindOptionType::Choice { choices: values.iter().map(choice).collect() }, values.first().copied())
}

/// Returns `option` with an effect only while the option called `other` is `value`.
fn usable_with(option: ProjectKindOption, other: &str, value: &str) -> ProjectKindOption {
    let condition = ProjectKindOptionUse { option_names: vec![other.to_owned()], value_combinations: vec![vec![value.to_owned()]] };
    ProjectKindOption { usable_with: Some(condition), ..option }
}

/// Returns the kind `short_name` whose editions, the newest first, have the frameworks and the options `editions`.
fn kind(short_name: &str, editions: Vec<(&[&str], Vec<ProjectKindOption>)>) -> KindRow {
    let framework = |value: &&str| ProjectKindFramework { value: (*value).to_owned(), name: format!("Name of {value}") };
    let editions = editions.into_iter().map(|(values, options)| ProjectKindEdition { frameworks: values.iter().map(framework).collect(), options }).collect();
    KindRow::new(&OfferedProjectKind { editions, ..offered_kind(short_name, None) })
}

/// Returns the page for `row`, of which nothing is remembered.
fn page(row: &KindRow) -> OptionPage {
    let mut page = OptionPage::default();
    page.set_kind(row, &RememberedOptions::default());
    page
}

/// Returns what a person created with `framework` and the option `option` of the kind `kind`.
fn created(kind: &str, framework: &str, (name, value): (&str, &str)) -> WantedCreation {
    WantedCreation {
        kind: kind.to_owned(),
        language: None,
        group: Some(format!("River.{kind}")),
        framework: Some(framework.to_owned()),
        name: "River".to_owned(),
        project_folder: PathBuf::from("River"),
        options: vec![ChosenProjectOption { name: name.to_owned(), value: value.to_owned() }],
        solution: SolutionPlace::New { name: "River".to_owned(), folder: PathBuf::from("River") },
    }
}

/// Returns the names of the options that `page` shows, each with its value and whether it has an effect.
fn shown(page: &OptionPage) -> Vec<(&str, Option<&str>, bool)> {
    page.rows().iter().map(|row| (row.option.name.as_str(), row.value.as_deref(), row.is_usable)).collect()
}

/// Returns the options that the .NET SDK is told for `page`, as pairs.
fn told(page: &OptionPage) -> Vec<(String, String)> {
    page.chosen_options().into_iter().map(|option| (option.name, option.value)).collect()
}

/// Covers NEWPROJ-037 and NEWPROJ-109: choices and check boxes are shown, texts and what is for containers only when the kind demands them.
#[test]
fn set_kind_when_options_are_not_for_the_page_should_leave_them_out() {
    // Arrange
    let demanded = |option| ProjectKindOption { is_required: true, ..option };
    let named = ProjectKindOption { display_name: "Use a Container".to_owned(), ..option("Boxed", ProjectKindOptionType::YesNo, None) };
    let options = vec![
        choice("Auth", &["None", "Individual"]),
        option("Aot", ProjectKindOptionType::YesNo, None),
        option("Port", ProjectKindOptionType::Number, Some("80")),
        option("EnableDocker", ProjectKindOptionType::YesNo, Some("true")),
        named,
        demanded(option("ContainerName", ProjectKindOptionType::Text, None)),
    ];

    // Act
    let page = page(&kind("web", vec![(&["net11.0"], options)]));

    // Assert
    assert_eq!(shown(&page), [("Auth", Some("None"), true), ("Aot", Some("false"), true), ("ContainerName", None, true)]);
    assert!(!page.is_right(), "a demanded value is missing");
}

/// Covers NEWPROJ-036 and NEWPROJ-109: without a memory the newest framework is chosen.
#[test]
fn set_kind_when_nothing_is_remembered_should_choose_the_newest_framework() {
    // Arrange
    let row = kind("console", vec![(&["net11.0", "wild"], Vec::new()), (&["net9.0"], Vec::new())]);

    // Act
    let page = page(&row);

    // Assert
    assert_eq!(page.framework(), Some("net11.0"));
    assert_eq!(page.frameworks().len(), 3);
}

/// Covers NEWPROJ-109: a remembered framework is chosen only when the kind offers it, and remembered options only for their own kind and as long as they fit.
#[test]
fn set_kind_when_choices_are_remembered_should_begin_with_those_that_fit() {
    // Arrange
    let editions = |frameworks| vec![(frameworks, vec![choice("Auth", &["None", "Individual"])])];
    let mut remembered = RememberedOptions::default();
    remembered.note(&created("web", "net9.0", ("Auth", "Individual")));
    let mut stale = RememberedOptions::default();
    stale.note(&created("web", "net9.0", ("Auth", "Gone")));
    let both: &[&str] = &["net11.0", "net9.0"];
    let cases = [
        ("web", both, &remembered, ("net9.0", "Individual")),
        ("console", both, &remembered, ("net9.0", "None")),
        ("web", &["net11.0"][..], &remembered, ("net11.0", "Individual")),
        ("web", both, &stale, ("net9.0", "None")),
    ];
    for (name, frameworks, memory, expected) in cases {
        let mut page = OptionPage::default();

        // Act
        page.set_kind(&kind(name, editions(frameworks)), memory);

        // Assert
        let auth = page.rows().first().and_then(|row| row.value.as_deref());
        assert_eq!((page.framework(), auth), (Some(expected.0), Some(expected.1)), "case: {name} with {frameworks:?}");
    }
}

/// Covers NEWPROJ-038: the same kind keeps what was chosen, and another one does not take it over.
#[test]
fn set_kind_when_the_kind_is_the_same_should_keep_the_choices() {
    // Arrange
    let editions = || vec![(&["net11.0", "net9.0"][..], vec![choice("Auth", &["None", "Individual"])])];
    let mut page = page(&kind("web", editions()));
    page.set_framework("net9.0").expect("the framework is offered");
    page.set_option("Auth", "Individual").expect("the value is offered");

    // Act
    page.set_kind(&kind("web", editions()), &RememberedOptions::default());
    let same = (page.framework().map(str::to_owned), told(&page).len());
    page.set_kind(&kind("console", editions()), &RememberedOptions::default());

    // Assert
    assert_eq!(same, (Some("net9.0".to_owned()), 1));
    assert_eq!((page.framework(), told(&page).len()), (Some("net11.0"), 0));
}

/// Covers NEWPROJ-109: the options are those of the first edition with the framework, and a choice stays for an option that both editions have.
#[test]
fn set_framework_when_another_edition_offers_it_should_show_its_options() {
    // Arrange
    let newest = vec![choice("Auth", &["None", "Individual"]), option("Aot", ProjectKindOptionType::YesNo, None)];
    let oldest = vec![choice("Auth", &["None", "Individual"])];
    let mut page = page(&kind("web", vec![(&["net11.0"], newest), (&["net9.0", "net11.0"], oldest)]));
    page.set_option("Auth", "Individual").expect("the value is offered");
    let before = page.rows().len();

    // Act
    let result = page.set_framework("net9.0");

    // Assert
    assert_eq!((result, before), (Ok(()), 2));
    assert_eq!(shown(&page), [("Auth", Some("Individual"), true)]);
}

#[test]
fn set_framework_when_the_kind_does_not_offer_it_should_change_nothing() {
    // Arrange
    let mut page = page(&kind("console", vec![(&["net11.0"], Vec::new())]));

    // Act
    let result = page.set_framework("net5.0");

    // Assert
    assert!(result.is_err_and(|reason| reason.contains("net5.0")));
    assert_eq!(page.framework(), Some("net11.0"));
}

/// Covers NEWPROJ-102: what the page does not show, what has no effect, and what an option cannot be are refused.
#[test]
fn set_option_when_it_cannot_be_should_refuse_it() {
    // Arrange
    let text = ProjectKindOption { is_required: true, ..option("Title", ProjectKindOptionType::Text, None) };
    let dead = usable_with(option("Https", ProjectKindOptionType::YesNo, None), "Auth", "Individual");
    let options = vec![choice("Auth", &["None", "Individual"]), dead, option("Hidden", ProjectKindOptionType::Text, None), text];
    let mut page = page(&kind("web", vec![(&["net11.0"], options)]));
    let before = page.rows().to_vec();
    let long = "x".repeat(ProjectMessageLimits::TEXT_LENGTH + 1);
    let cases = [("Unknown", "true"), ("Hidden", "x"), ("Https", "true"), ("Auth", "Other"), ("Title", long.as_str())];
    for (name, value) in cases {
        // Act
        let result = page.set_option(name, value);

        // Assert
        assert!(result.is_err_and(|reason| reason.contains(name)), "case: {name}");
        assert_eq!(page.rows(), before, "case: {name}");
    }
    assert_eq!(page.set_option("Title", &"x".repeat(ProjectMessageLimits::TEXT_LENGTH)), Ok(()), "the longest text can be told");
}

#[test]
fn set_option_when_a_check_box_gets_another_word_should_refuse_it() {
    // Arrange
    let mut page = page(&kind("web", vec![(&["net11.0"], vec![option("Aot", ProjectKindOptionType::YesNo, None)])]));

    // Act
    let results = ["yes", "true"].map(|value| page.set_option("Aot", value).is_ok());

    // Assert
    assert_eq!(results, [false, true]);
    assert!(page.rows().first().is_some_and(OptionRow::is_checked));
}

/// Covers NEWPROJ-037 and NEWPROJ-109: an option without an effect counts with its default for those that depend on it, whatever was chosen before, and a
/// condition can name the framework.
#[test]
fn rows_when_options_depend_on_each_other_should_follow_the_chain() {
    // Arrange
    let options = vec![
        choice("Auth", &["None", "Individual"]),
        usable_with(option("Https", ProjectKindOptionType::YesNo, None), "Auth", "individual"),
        usable_with(option("Port", ProjectKindOptionType::YesNo, None), "Https", "TRUE"),
        usable_with(option("Aot", ProjectKindOptionType::YesNo, None), "Framework", "net11.0"),
    ];
    let mut page = page(&kind("web", vec![(&["net11.0", "net9.0"], options)]));
    let usable = |shown: &OptionPage| shown.rows().iter().map(|row| row.is_usable).collect::<Vec<_>>();
    let first = usable(&page);
    for (name, value) in [("Auth", "Individual"), ("Https", "true"), ("Port", "true"), ("Aot", "true")] {
        page.set_option(name, value).expect("the option has an effect");
    }
    let (all, all_told) = (usable(&page), told(&page).len());

    // Act
    page.set_option("Auth", "None").expect("the value is offered");
    page.set_framework("net9.0").expect("the framework is offered");

    // Assert
    assert_eq!((first, all, all_told), (vec![true, false, false, true], vec![true; 4], 4));
    assert_eq!(usable(&page), [true, false, false, false]);
    assert_eq!(told(&page), []);
}

/// Options that switch each other off, which no kind should have, end all the same.
#[test]
fn rows_when_options_depend_in_a_circle_should_come_to_an_end() {
    // Arrange
    let circle = |name, other| usable_with(option(name, ProjectKindOptionType::YesNo, None), other, "true");
    let mut options = vec![usable_with(option("Self", ProjectKindOptionType::YesNo, Some("true")), "Self", "false")];
    options.extend([circle("One", "Two"), circle("Two", "One")]);

    // Act
    let page = page(&kind("web", vec![(&["net11.0"], options)]));

    // Assert
    assert_eq!(page.rows().len(), 3);
    assert!(page.is_right());
}

/// Covers NEWPROJ-109: only what differs from the default is told, and what the kind demands always.
#[test]
fn chosen_options_when_values_are_the_defaults_should_tell_only_the_demanded_ones() {
    // Arrange
    let demanded = ProjectKindOption { is_required: true, ..choice("Style", &["Plain", "Rich"]) };
    let options = vec![choice("Auth", &["None", "Individual"]), demanded, option("Aot", ProjectKindOptionType::YesNo, None)];
    let mut page = page(&kind("web", vec![(&["net11.0"], options)]));
    let before = told(&page);

    // Act
    page.set_option("Aot", "true").expect("the value is possible");

    // Assert
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    assert_eq!(before, [pair("Style", "Plain")]);
    assert_eq!(told(&page), [pair("Style", "Plain"), pair("Aot", "true")]);
}

/// Covers NEWPROJ-109: a demanded value that is blank keeps the project from being created.
#[test]
fn is_right_when_a_demanded_value_is_blank_should_be_false() {
    // Arrange
    let title = ProjectKindOption { is_required: true, ..option("Title", ProjectKindOptionType::Text, None) };
    let mut page = page(&kind("web", vec![(&["net11.0"], vec![title])]));

    // Act
    let results = ["  ", "River", ""].map(|value| {
        page.set_option("Title", value).expect("a text can be anything");
        (page.is_right(), page.rows().iter().any(|row| row.problem().is_some()), page.chosen_options().len())
    });

    // Assert
    assert_eq!(results, [(false, true, 0), (true, false, 1), (false, true, 0)]);
}

#[test]
fn value_text_when_the_option_is_a_choice_should_be_the_name_of_the_value() {
    // Arrange
    let options = vec![choice("Auth", &["None", "Individual"]), ProjectKindOption { default_value: None, ..choice("Empty", &["One"]) }];

    // Act
    let page = page(&kind("web", vec![(&["net11.0"], options)]));

    // Assert
    assert_eq!(page.rows().iter().map(OptionRow::value_text).collect::<Vec<_>>(), ["Display None", ""]);
}
