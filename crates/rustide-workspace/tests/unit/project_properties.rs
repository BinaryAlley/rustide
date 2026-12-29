//! Unit tests for [`ProjectProperties`].

use std::path::Path;

use proptest::prelude::*;
use rustide_host_protocol::ConfigurationPair;

use crate::{BuildEvent, BuildEventEntry, ProjectProperties, ProjectPropertiesError, PropertyEntry, PropertyScope};

/// A project file as a new console program has it.
const NEW_PROGRAM: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <Nullable>enable</Nullable>
  </PropertyGroup>

</Project>
"#;

/// The same file with a value for the configuration `Debug`.
const WITH_DEBUG_GROUP: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <Nullable>enable</Nullable>
  </PropertyGroup>

  <PropertyGroup Condition="'$(Configuration)|$(Platform)'=='Debug|AnyCPU'">
    <Optimize>true</Optimize>
  </PropertyGroup>

</Project>
"#;

/// Returns the project file with the text `text`.
fn project(text: &str) -> ProjectProperties {
    ProjectProperties::parse(Path::new("River.Gate.csproj"), text).expect("the project text is valid")
}

/// Returns the pair of `configuration` and `AnyCPU`.
fn pair(configuration: &str) -> ConfigurationPair {
    ConfigurationPair { configuration: configuration.to_owned(), platform: "AnyCPU".to_owned() }
}

/// Returns the values of the entries of `file` for `name`.
fn values(file: &ProjectProperties, name: &str) -> Vec<String> {
    file.entries(name).into_iter().map(|entry| entry.value).collect()
}

/// Covers PROJPROP-032: a new entry goes to the end of the first group without a condition, and nothing else changes.
#[test]
fn with_value_when_the_property_is_missing_should_add_it_at_the_end_of_the_first_group() {
    // Act
    let changed = project(NEW_PROGRAM).with_value("AllowUnsafeBlocks", "true");

    // Assert
    let expected =
        NEW_PROGRAM.replace("    <Nullable>enable</Nullable>\n", "    <Nullable>enable</Nullable>\n    <AllowUnsafeBlocks>true</AllowUnsafeBlocks>\n");
    assert_eq!(changed.text(), expected);
}

/// Covers PROJPROP-032: an entry is changed where it stands, whatever is around it.
#[test]
fn with_value_when_the_property_is_there_should_change_only_its_value() {
    let cases = [
        ("a value", "<Nullable>enable</Nullable>", "<Nullable>disable</Nullable>"),
        ("no value", "<Nullable></Nullable>", "<Nullable>disable</Nullable>"),
        ("a single tag", "<Nullable />", "<Nullable>disable</Nullable>"),
        ("another letter case", "<nullable>enable</nullable>", "<nullable>disable</nullable>"),
        ("a comment behind it", "<Nullable>enable</Nullable> <!-- strict -->", "<Nullable>disable</Nullable> <!-- strict -->"),
    ];
    for (name, before, after) in cases {
        // Arrange
        let text = NEW_PROGRAM.replace("<Nullable>enable</Nullable>", before);

        // Act
        let changed = project(&text).with_value("Nullable", "disable");

        // Assert
        assert_eq!(changed.text(), text.replace(before, after), "case: {name}");
    }
}

/// Covers PROJPROP-032 and FILEOP-090: the line ends and the mark at the beginning stay.
#[test]
fn with_value_when_the_file_has_a_mark_and_windows_line_ends_should_keep_them() {
    // Arrange
    let text = format!("\u{FEFF}{}", NEW_PROGRAM.replace('\n', "\r\n"));

    // Act
    let changed = project(&text).with_value("AllowUnsafeBlocks", "true").with_pair_value("Optimize", "true", &pair("Debug"));

    // Assert
    assert!(changed.text().starts_with('\u{FEFF}'), "the mark must stay");
    assert_eq!(changed.text().matches('\n').count(), changed.text().matches("\r\n").count(), "every line must end as before");
}

/// Covers PROJPROP-032: the text of a value is written so that XML reads it as it was.
#[test]
fn with_value_when_the_value_has_special_characters_should_be_read_back_the_same() {
    for value in ["a & b", "<none>", "\"quoted\" 'text'", "$(DefineConstants);WATER", "é𝄞", ""] {
        // Act
        let changed = project(NEW_PROGRAM).with_value("AssemblyName", value);

        // Assert
        assert_eq!(values(&changed, "AssemblyName"), [value]);
    }
}

/// Covers PROJPROP-032: a file without a group gets one.
#[test]
fn with_value_when_there_is_no_group_without_a_condition_should_add_one() {
    for text in ["<Project Sdk=\"Microsoft.NET.Sdk\" />", "<Project>\n</Project>\n", "<Project>\n  <PropertyGroup Condition=\"'$(CI)'!=''\" />\n</Project>\n"] {
        // Act
        let changed = project(text).with_value("Nullable", "enable");

        // Assert
        let expected = [PropertyEntry { scope: PropertyScope::Always, value: "enable".to_owned() }];
        assert_eq!(project(changed.text()).entries("Nullable"), expected, "case: {text}");
    }
}

/// Covers PROJPROP-033: the group for a configuration is made behind the first one, laid out as that is.
#[test]
fn with_pair_value_when_there_is_no_group_for_the_configuration_should_add_one_behind_the_first() {
    // Act
    let changed = project(NEW_PROGRAM).with_pair_value("Optimize", "true", &pair("Debug"));

    // Assert
    assert_eq!(changed.text(), WITH_DEBUG_GROUP);
}

/// Covers PROJPROP-033: each configuration has one group, in which its values stand together.
#[test]
fn with_pair_value_when_several_values_are_set_should_use_one_group_for_each_configuration() {
    // Act
    let changed = project(WITH_DEBUG_GROUP)
        .with_pair_value("DebugType", "none", &pair("Debug"))
        .with_pair_value("Optimize", "false", &pair("Release"))
        .with_pair_value("Optimize", "false", &pair("debug"));

    // Assert
    assert_eq!(changed.text().matches("<PropertyGroup Condition").count(), 2, "{}", changed.text());
    let expected = [("Debug", "false"), ("Release", "false")]
        .map(|(configuration, value)| PropertyEntry { scope: PropertyScope::Pair(pair(configuration)), value: value.to_owned() });
    assert_eq!(changed.entries("Optimize"), expected);
}

/// Covers PROJPROP-033: one value for all takes the entries of the configurations out, with the groups that become empty.
#[test]
fn with_value_when_configurations_have_values_should_leave_one_entry_without_a_condition() {
    // Act
    let changed = project(WITH_DEBUG_GROUP).with_value("Optimize", "true");

    // Assert
    let expected = NEW_PROGRAM.replace("    <Nullable>enable</Nullable>\n", "    <Nullable>enable</Nullable>\n    <Optimize>true</Optimize>\n");
    assert_eq!(changed.text(), expected);
}

/// Covers PROJPROP-033: a group that holds something else stays.
#[test]
fn without_when_a_group_holds_something_else_should_keep_the_group() {
    for other in ["<DebugType>none</DebugType>", "<!-- for the lock -->"] {
        // Arrange
        let text = WITH_DEBUG_GROUP.replace("    <Optimize>true</Optimize>\n", &format!("    <Optimize>true</Optimize>\n    {other}\n"));

        // Act
        let changed = project(&text).without("Optimize");

        // Assert
        assert_eq!(changed.text(), text.replace("    <Optimize>true</Optimize>\n", ""), "case: {other}");
    }
}

/// Covers PROJPROP-034: the entry goes, and the rest stays.
#[test]
fn without_when_the_property_is_there_should_take_every_entry_out() {
    // Act
    let changed = project(WITH_DEBUG_GROUP).without("Optimize").without("Nullable");

    // Assert
    assert_eq!(changed.text(), NEW_PROGRAM.replace("    <Nullable>enable</Nullable>\n", ""));
}

/// Covers PROJPROP-034: nothing changes for a property that the file does not set.
#[test]
fn without_when_the_property_is_missing_should_change_nothing() {
    // Act
    let changed = project(NEW_PROGRAM).without("Optimize");

    // Assert
    assert_eq!(changed.text(), NEW_PROGRAM);
}

/// Covers PROJPROP-036: a condition of another kind is told apart, and its entry is left alone.
#[test]
fn entries_when_conditions_are_of_another_kind_should_tell_them_apart() {
    let cases = [
        "<PropertyGroup Condition=\"'$(Configuration)'=='Debug'\"><Optimize>true</Optimize></PropertyGroup>",
        "<PropertyGroup><Optimize Condition=\"'$(CI)'!=''\">true</Optimize></PropertyGroup>",
        "<PropertyGroup Condition=\"'$(Configuration)|$(Platform)'=='Debug|AnyCPU' Or '$(CI)'==''\"><Optimize>true</Optimize></PropertyGroup>",
        "<Choose><When Condition=\"true\"><PropertyGroup><Optimize>true</Optimize></PropertyGroup></When></Choose>",
    ];
    for case in cases {
        // Arrange
        let file = project(&format!("<Project>{case}</Project>"));

        // Act
        let (entries, left) = (file.entries("Optimize"), file.without("Optimize"));

        // Assert
        assert!(matches!(entries.as_slice(), [PropertyEntry { scope: PropertyScope::Condition(_), value }] if value == "true"), "case: {case}: {entries:?}");
        assert_eq!(left.text(), file.text(), "case: {case}");
    }
}

/// Covers PROJPROP-033: the condition is understood with spaces and at the entry itself too.
#[test]
fn entries_when_a_condition_names_a_pair_should_return_the_pair() {
    let cases = [
        "<PropertyGroup Condition=\" '$(Configuration)|$(Platform)' == 'Debug|AnyCPU' \"><Optimize>true</Optimize></PropertyGroup>",
        "<PropertyGroup><Optimize Condition=\"'$(Configuration)|$(Platform)'=='Debug|AnyCPU'\">true</Optimize></PropertyGroup>",
    ];
    for case in cases {
        // Act
        let entries = project(&format!("<Project>{case}</Project>")).entries("Optimize");

        // Assert
        assert_eq!(entries, [PropertyEntry { scope: PropertyScope::Pair(pair("Debug")), value: "true".to_owned() }], "case: {case}");
    }
}

/// Covers PROJPROP-021: what only a target sets while it runs is no value of the project.
#[test]
fn entries_when_a_target_sets_the_property_should_leave_it_out() {
    // Act
    let entries = project("<Project><Target Name=\"T\"><PropertyGroup><Optimize>true</Optimize></PropertyGroup></Target></Project>").entries("Optimize");

    // Assert
    assert_eq!(entries, []);
}

/// Covers PROJPROP-022: comments in a value do not count.
#[test]
fn entries_when_a_value_holds_a_comment_should_leave_it_out() {
    // Act
    let file = project("<Project><PropertyGroup><NoWarn>CS1<!-- old -->;<![CDATA[CS2&]]></NoWarn></PropertyGroup></Project>");

    // Assert
    assert_eq!(values(&file, "NoWarn"), ["CS1;CS2&"]);
}

/// Covers PROJPROP-041, the build events: the commands stand in a target, one in each line.
#[test]
fn with_event_when_commands_are_set_should_write_a_target_and_read_it_back() {
    for (event, target) in [(BuildEvent::Before, "BeforeTargets=\"PreBuildEvent\""), (BuildEvent::After, "AfterTargets=\"PostBuildEvent\"")] {
        // Act
        let changed = project(NEW_PROGRAM).with_event(event, "echo \"a\" & echo b\necho c").expect("the event can be set");

        // Assert
        assert!(changed.text().contains(target), "{}", changed.text());
        assert_eq!(changed.event(event), BuildEventEntry::Commands("echo \"a\" & echo b\necho c".to_owned()));
        let again = changed.with_event(event, "echo 'd'").expect("the event can be changed");
        assert_eq!(again.event(event), BuildEventEntry::Commands("echo 'd'".to_owned()));
        assert_eq!(again.text().matches("<Target").count(), 1, "{}", again.text());
        assert_eq!(again.with_event(event, " ").expect("the event can be taken out").event(event), BuildEventEntry::Missing);
    }
}

/// Covers PROJPROP-041, the build events: the property of older projects is used where it stands.
#[test]
fn with_event_when_the_file_has_the_property_should_change_the_property() {
    // Arrange
    let text = NEW_PROGRAM.replace("<Nullable>enable</Nullable>", "<PostBuildEvent>echo a</PostBuildEvent>");

    // Act
    let changed = project(&text).with_event(BuildEvent::After, "echo b").expect("the event can be changed");

    // Assert
    assert_eq!(project(&text).event(BuildEvent::After), BuildEventEntry::Commands("echo a".to_owned()));
    assert_eq!(changed.text(), text.replace("echo a", "echo b"));
}

/// Covers PROJPROP-036: a target that does more than run commands is not overwritten.
#[test]
fn with_event_when_a_target_does_something_else_should_refuse() {
    let cases = [
        "<Target Name=\"T\" AfterTargets=\"PostBuildEvent\"><Exec Command=\"echo a\" /><Copy SourceFiles=\"a\" /></Target>",
        "<Target Name=\"T\" AfterTargets=\"PostBuildEvent\" Condition=\"'$(CI)'==''\"><Exec Command=\"echo a\" /></Target>",
        "<Target Name=\"T\" AfterTargets=\"Build;PostBuildEvent\"><Exec Command=\"echo a\" Condition=\"false\" /></Target>",
    ];
    for case in cases {
        // Arrange
        let file = project(&format!("<Project>{case}</Project>"));

        // Act
        let result = file.with_event(BuildEvent::After, "echo b");

        // Assert
        assert_eq!(file.event(BuildEvent::After), BuildEventEntry::Other("echo a".to_owned()), "case: {case}");
        assert_eq!(result, Err(ProjectPropertiesError::OtherEvent { path: "River.Gate.csproj".into() }), "case: {case}");
    }
}

/// Covers the edge case of a broken file.
#[test]
fn parse_when_the_text_is_no_project_should_say_so() {
    for text in ["", "no xml", "<Project>", "<Solution />", "<Project><PropertyGroup></Project>"] {
        // Act
        let result = ProjectProperties::parse(Path::new("River.Gate.csproj"), text);

        // Assert
        let error = result.expect_err("a broken file must be rejected");
        assert!(error.to_string().starts_with("River.Gate.csproj cannot be read"), "case: {text}: {error}");
    }
}

proptest! {
    /// Covers PROJPROP-032 to PROJPROP-034: whatever is written is read back, and taking it out gives the file as it was.
    #[test]
    fn without_when_a_value_was_added_should_return_the_text_before(value in "[^\\r\\p{Cc}]{0,24}", is_for_pair in any::<bool>()) {
        // Arrange
        let before = project(NEW_PROGRAM);

        // Act
        let changed = if is_for_pair { before.with_pair_value("NoWarn", &value, &pair("Release")) } else { before.with_value("NoWarn", &value) };

        let after = changed.without("NoWarn");

        // Assert
        prop_assert_eq!(values(&changed, "NoWarn"), [value]);
        prop_assert_eq!(after.text(), NEW_PROGRAM);
    }
}

/// Covers PROJPROP-033 and PROJPROP-034.
#[test]
fn without_pair_value_when_two_configurations_have_values_should_take_out_that_of_the_pair_alone() {
    // Arrange
    let both = project(WITH_DEBUG_GROUP).with_pair_value("Optimize", "false", &pair("Release"));

    // Act
    let changed = both.without_pair_value("Optimize", &pair("Debug"));

    // Assert
    let left = changed.entries("Optimize");
    assert_eq!(left.iter().map(|entry| (entry.value.as_str(), &entry.scope)).collect::<Vec<_>>(), [("false", &PropertyScope::Pair(pair("Release")))]);
    assert!(!changed.text().contains("Debug|AnyCPU"), "a group that becomes empty goes: {}", changed.text());
}

/// Covers PROJPROP-034.
#[test]
fn without_pair_value_when_only_other_entries_are_there_should_change_nothing() {
    // Arrange
    let file = project(WITH_DEBUG_GROUP);

    // Act
    let changed = file.without_pair_value("Nullable", &pair("Debug"));

    // Assert
    assert_eq!(changed.text(), WITH_DEBUG_GROUP);
}
