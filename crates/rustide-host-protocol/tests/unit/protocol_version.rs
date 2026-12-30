//! Unit tests for [`PROTOCOL_VERSION`].

use crate::PROTOCOL_VERSION;

/// Covers GOTOALL-022, EXPREAD-010, EXPREAD-011, RENAME-026, RENAME-028, QUICKACT-022, QUICKACT-025, NEWPROJ-114, NEWPROJ-080, BUILDCONFIG-025 and
/// PROJPROP-043, OPTNUGET-012, SECTX-058, USINGS-040, TESTEXP-100, REFHINT-033: version 40 has the messages about
/// collectors that take part in a run of tests, and those that find the callers of a member; two versions 39 each had one of them. Version 38
/// has the messages that organize using directives. Version 37 can name the projects that are unloaded. Version 33 has the global usings among what a project
/// comes to and the messages about the NuGet configuration files; versions 31 and 32 each had one of them. Version 30 has the messages about the properties of
/// a project, the parameters of a call, the list of all declarations and packages. Version 29 has the messages about reading an expression. Version 28 has the
/// messages about renaming. Version 27 has the messages about quick actions. Version 26 can say that a `global.json` brings an SDK along. Version 25 has the
/// messages that list kinds of projects and create one. Version 24 has the path of the solution in the request to evaluate projects.
#[test]
fn protocol_version_when_read_should_be_the_version_that_knows_project_properties_and_packages() {
    // Act
    let version = PROTOCOL_VERSION;

    // Assert
    assert_eq!(version, 40);
}
