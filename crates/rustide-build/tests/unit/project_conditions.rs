//! Unit tests for [`ConditionRenames`].

use proptest::prelude::*;
use rustide_workspace::ConfigurationRenames;

use crate::project_conditions::ConditionRenames;

/// Returns the renamings of the configuration Release to Live and of the platform x86 to ARM.
fn renames() -> ConfigurationRenames {
    let mut renames = ConfigurationRenames::default();
    renames.configurations.rename("Release", "Live");
    renames.platforms.rename("x86", "ARM");
    renames
}

/// Covers BUILDCONFIG-055: every comparison with an old name gets the new one, whatever its spaces, quotes, letter case and order, and nothing stays unclear.
#[test]
fn of_when_a_condition_compares_with_an_old_name_should_replace_it() {
    let cases = [
        ("'$(Configuration)' == 'Release'", "'$(Configuration)' == 'Live'"),
        (" '$(configuration)|$(PLATFORM)'=='release|X86' ", " '$(configuration)|$(PLATFORM)'=='Live|ARM' "),
        ("'$(Configuration)|$(Platform)' == 'Release|AnyCPU'", "'$(Configuration)|$(Platform)' == 'Live|AnyCPU'"),
        ("'$(Platform)|$(Configuration)' == ' x86 | Release '", "'$(Platform)|$(Configuration)' == ' ARM | Live '"),
        ("'$(TargetFramework)|$(Configuration)' == 'Release|Release'", "'$(TargetFramework)|$(Configuration)' == 'Release|Live'"),
        ("$(Configuration)==Release", "$(Configuration)==Live"),
        ("'Release' != $(Configuration)", "'Live' != $(Configuration)"),
        (
            "!('$(Configuration)'=='Release' And '$(Platform)' != 'x86') or '$(A)'=='1'",
            "!('$(Configuration)'=='Live' And '$(Platform)' != 'ARM') or '$(A)'=='1'",
        ),
        ("'$(Configuration)' == 'Debug' or '$(Configuration)' == 'Release'", "'$(Configuration)' == 'Debug' or '$(Configuration)' == 'Live'"),
    ];
    for (condition, expected) in cases {
        // Act
        let found = ConditionRenames::of(condition, &renames());

        // Assert
        assert_eq!((found.applied_to(condition).as_str(), found.unclear.as_slice()), (expected, &[][..]), "case: {condition}");
    }
}

/// Covers BUILDCONFIG-055: a new name with characters that mean something in a condition is written so that it means itself, is found again, and does not
/// replace a name without quotes, which would break the condition.
#[test]
fn of_when_the_new_name_has_special_characters_should_keep_the_condition_valid() {
    // Arrange
    let mut to_special = ConfigurationRenames::default();
    to_special.configurations.rename("Release", "It's 100%");
    let mut from_special = ConfigurationRenames::default();
    from_special.configurations.rename("It's 100%", "Release");
    let (plain, special, bare) = ("'$(Configuration)'=='Release'", "'$(Configuration)'=='It%27s 100%25'", "$(Configuration) == Release");

    // Act
    let found = [(plain, &to_special), (special, &from_special), (bare, &to_special)].map(|(condition, renames)| ConditionRenames::of(condition, renames));

    // Assert
    let [there, back, unquoted] = found;
    assert_eq!((there.applied_to(plain).as_str(), back.applied_to(special).as_str()), (special, plain));
    assert_eq!((unquoted.applied_to(bare).as_str(), unquoted.unclear), (bare, vec!["Release".to_owned()]));
}

/// Covers BUILDCONFIG-055: what is no comparison with the configuration or platform stays, and only what may still mean an old name is told.
#[test]
fn of_when_a_condition_does_something_else_should_leave_it_and_tell_what_may_mean_an_old_name() {
    let cases: [(&str, &[&str]); 14] = [
        ("$(Configuration.Contains('Release'))", &["Release"]),
        ("$([System.String]::Copy('$(Configuration)').StartsWith('release'))", &["Release"]),
        ("'$(Configuration.ToLower())' == 'release'", &["Release"]),
        ("'$(Configuration)' == 'Release", &["Release"]),
        ("'$(Configuration)$(Platform)' == 'Release x86'", &["Release", "x86"]),
        ("'$(Configuration)' == 'Release|x86'", &["Release", "x86"]),
        ("'$(Configuration)' == 'Release_Linux'", &[]),
        ("$(Configuration.Contains('ReleaseLinux'))", &[]),
        ("'$(PlatformTarget)' == 'x86'", &[]),
        ("'$(Channel)' == 'Release'", &[]),
        ("Exists('Release')", &[]),
        ("'$(Configuration)' == ''", &[]),
        ("'$(Configuration", &[]),
        ("", &[]),
    ];
    for (condition, unclear) in cases {
        // Act
        let found = ConditionRenames::of(condition, &renames());

        // Assert
        assert_eq!((found.applied_to(condition).as_str(), found.unclear), (condition, unclear.iter().map(|name| (*name).to_owned()).collect()));
    }
}

/// Covers BUILDCONFIG-055: in one condition the comparisons that Rustide knows are changed, although another part stays unclear.
#[test]
fn of_when_only_a_part_is_clear_should_replace_that_and_tell_the_rest() {
    // Arrange
    let condition = "'$(Configuration)' == 'Release' or $(Configuration.EndsWith('-Release'))";

    // Act
    let found = ConditionRenames::of(condition, &renames());

    // Assert
    assert_eq!(found.applied_to(condition), "'$(Configuration)' == 'Live' or $(Configuration.EndsWith('-Release'))");
    assert_eq!(found.unclear, ["Release"]);
}

proptest! {
    /// Covers BUILDCONFIG-055: whatever a condition is, a renaming of names that are not in it changes nothing.
    #[test]
    fn of_when_no_old_name_is_there_should_change_nothing(condition in "[$()'|=! a-dé.<,]{0,40}") {
        // Act
        let found = ConditionRenames::of(&condition, &renames());

        // Assert
        prop_assert_eq!(found, ConditionRenames::default());
    }
}
