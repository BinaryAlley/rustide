//! Unit tests for [`PropertyChange`] and the values that rows take.

use std::path::Path;

use super::*;
use crate::property_table::find_row;

/// A project file as a new console program has it, with Windows line ends.
const TEXT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n\r\n  <PropertyGroup>\r\n    <OutputType>Exe</OutputType>\r\n    <TargetFramework>net9.0</TargetFramework>\r\n  </PropertyGroup>\r\n\r\n</Project>\r\n";

/// Returns the row `name`.
fn row(name: &str) -> &'static PropertyRow {
    find_row(name).expect("the table has the row")
}

/// Returns `text` after the row `name` was changed by `work`.
fn changed(text: &str, name: &str, work: PropertyWork) -> String {
    let file = ProjectFile::read(Path::new("River.Gate.csproj"), text).expect("the text is a project");
    PropertyChange { row: row(name), work }.apply(&file).expect("the change can be made").text().to_owned()
}

/// Returns the work that sets `value` for the configurations `configurations`, or for all when there are none.
fn set(value: &str, configurations: &[&str]) -> PropertyWork {
    let pair = |name: &&str| ConfigurationPair { configuration: (*name).to_owned(), platform: "AnyCPU".to_owned() };
    let pairs = (!configurations.is_empty()).then(|| configurations.iter().map(pair).collect());
    PropertyWork::Set { value: value.to_owned(), pairs, present: String::new() }
}

/// Covers PROJPROP-032: nothing but the entry changes, and the line ends stay.
#[test]
fn apply_when_a_value_is_new_should_add_one_line_and_change_nothing_else() {
    // Act
    let text = changed(TEXT, "nullable", set("enable", &[]));

    // Assert
    assert_eq!(text.replace("    <Nullable>enable</Nullable>\r\n", ""), TEXT);
    assert_ne!(text, TEXT);
}

/// Covers PROJPROP-033: only the configuration that changed gets a value, and one value for all takes its place again.
#[test]
fn apply_when_a_configuration_gets_a_value_should_write_it_for_that_one_until_the_row_is_unified() {
    // Act
    let varied = changed(TEXT, "optimize-code", set("true", &["Debug"]));
    let unified = changed(&varied, "optimize-code", PropertyWork::Unify);

    // Assert
    assert!(varied.contains("'$(Configuration)|$(Platform)'=='Debug|AnyCPU'") && !varied.contains("Release"), "{varied}");
    assert_eq!(unified.matches("<Optimize>true</Optimize>").count(), 1);
    assert!(!unified.contains("Condition"), "{unified}");
}

/// Covers PROJPROP-034.
#[test]
fn apply_when_a_row_is_reset_should_give_back_the_text_from_before_its_value() {
    // Arrange
    let with_value = changed(TEXT, "nullable", set("enable", &[]));

    // Act
    let text = changed(&with_value, "nullable", PropertyWork::Reset { pairs: None });

    // Assert
    assert_eq!(text, TEXT);
}

/// Covers PROJPROP-041: the three rows of the framework write one property.
#[test]
fn apply_when_a_part_of_the_framework_changes_should_keep_the_others() {
    // Act
    let with_system = changed(TEXT, "target-system", set("windows", &[]));
    let with_version = changed(&with_system, "target-framework", set("net10.0", &[]));

    // Assert
    assert_eq!(with_system, TEXT.replace("net9.0", "net9.0-windows"));
    assert_eq!(with_version, TEXT.replace("net9.0", "net10.0-windows"));
}

/// Covers PROJPROP-041: the commands go into a target, and go with it.
#[test]
fn apply_when_an_event_is_set_and_emptied_should_leave_no_target_behind() {
    // Act
    let with_event = changed(TEXT, "pre-build-event", set("echo before", &[]));
    let without_event = changed(&with_event, "pre-build-event", PropertyWork::Reset { pairs: None });

    // Assert
    assert!(with_event.contains("<Target ") && with_event.contains("echo before"), "{with_event}");
    assert!(!without_event.contains("<Target "), "{without_event}");
}

/// Covers PROJPROP-032: an empty text is a value of its own, while an empty entry of a list is none.
#[test]
fn apply_when_a_value_is_empty_should_write_it_for_a_text_and_take_out_that_of_a_list() {
    // Arrange
    let with_object = changed(TEXT, "startup-object", set("River.Gate.Program", &[]));

    // Act
    let emptied_text = changed(TEXT, "default-namespace", set("", &[]));
    let emptied_list = changed(&with_object, "startup-object", set("", &[]));

    // Assert
    assert!(emptied_text.contains("RootNamespace"), "{emptied_text}");
    assert_eq!(emptied_list, TEXT);
}

/// Covers PROJPROP-032 and PROJPROP-050.
#[test]
fn written_value_when_the_input_fits_should_return_what_the_file_has() {
    // Arrange
    let choices = [("enable".to_owned(), "Enable".to_owned()), ("disable".to_owned(), "Disable".to_owned())];

    // Act
    let values = [
        written_value(row("nullable"), "Enable", &choices),
        written_value(row("unsafe-code"), "TRUE", &[]),
        written_value(row("implicit-usings"), "true", &[]),
        written_value(row("implicit-usings"), "disable", &[]),
        written_value(row("assembly-name"), " River.Gate ", &[]),
        written_value(row("conditional-symbols"), "FAST; SMALL,FAST2", &[]),
        written_value(row("conditional-symbols"), " ; ", &[]),
        written_value(row("pre-build-event"), "echo a\r\necho b", &[]),
    ];

    // Assert
    let expected = ["enable", "true", "enable", "disable", "River.Gate", "$(DefineConstants);FAST;SMALL;FAST2", "", "echo a\r\necho b"];
    assert_eq!(values, expected.map(|value| Ok(value.to_owned())));
}

/// Covers PROJPROP-050: what cannot be a value is refused, so that nothing strange gets into the file.
#[test]
fn written_value_when_the_input_is_hostile_should_refuse_it() {
    // Arrange
    let choices = [("enable".to_owned(), "Enable".to_owned())];
    let too_long = "a".repeat(MAXIMUM_LENGTH + 1);
    let inputs = [
        ("nullable", "sometimes"),
        ("nullable", ""),
        ("unsafe-code", "perhaps"),
        ("assembly-name", "River\nGate"),
        ("assembly-name", "River\0Gate"),
        ("assembly-name", too_long.as_str()),
        ("conditional-symbols", "1FAST"),
        ("conditional-symbols", "FAST;A-B"),
        ("pre-build-event", "echo \u{1b}"),
    ];

    // Act
    let accepted: Vec<&str> = inputs.iter().filter(|(name, input)| written_value(row(name), input, &choices).is_ok()).map(|(name, _)| *name).collect();

    // Assert
    assert_eq!(accepted, Vec::<&str>::new());
}

/// Covers PROJPROP-041.
#[test]
fn added_symbols_when_others_are_named_too_should_leave_those_out() {
    // Act
    let added = ["$(DefineConstants);FAST;SMALL", "FAST", "$(defineconstants)", ""].map(added_symbols);

    // Assert
    assert_eq!(added, ["FAST;SMALL", "FAST", "", ""]);
}
