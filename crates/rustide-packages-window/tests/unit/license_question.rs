//! Unit tests for [`license_question`].

use rustide_host_protocol::PackageIdentity;

use super::*;
use crate::packages_permission::ASK_PACKAGE_SOURCES;

/// Returns the demand of the package `name` with `license`.
fn demand(name: &str, license: Option<PackageLicense>) -> PackageLicenseDemand {
    PackageLicenseDemand { package: PackageIdentity { name: name.to_owned(), version: "1.0.0".to_owned() }, authors: None, license }
}

/// Covers NUGET-033 and NUGET-043: declining is the default and the way out, and only a person answers.
#[test]
fn accept_licenses_should_be_for_people_and_decline_by_itself() {
    // Act
    let defaults: Vec<&str> = ACCEPT_LICENSES.answers.iter().filter(|answer| answer.is_default && answer.is_way_out).map(|answer| answer.id).collect();

    // Assert
    assert_eq!(defaults, [DECLINE.id]);
    assert!(ACCEPT_LICENSES.user_only.is_some());
}

/// Covers NUGET-033: every package is listed, whatever it says about its license.
#[test]
fn license_question_when_licenses_differ_should_list_every_package_with_its_license() {
    // Arrange
    let address = "https://example.com/license".to_owned();
    let demands = [
        demand("Expression", Some(PackageLicense::Expression { expression: "MIT".to_owned(), address: Some(address.clone()) })),
        demand("File", Some(PackageLicense::File { address: None })),
        demand("Address", Some(PackageLicense::Address { address })),
        demand("Nothing", None),
    ];

    // Act
    let question = license_question(&demands, "Shop", CommandOrigin::User, &ReadingNeeds::from(Some(&ASK_PACKAGE_SOURCES)));

    // Assert
    let line = |item: QuestionItem| item.guarded(Some(&ASK_PACKAGE_SOURCES), "A line about a package");
    let address = "https://example.com/license";
    let expected = [
        line(QuestionItem::new("Expression").bold()),
        line(QuestionItem::new("License:").with_detail("MIT").with_link(address)),
        line(QuestionItem::new("File").bold()),
        line(QuestionItem::new("License:").with_detail("a text in the package")),
        line(QuestionItem::new("Address").bold()),
        line(QuestionItem::new("License:").with_detail("View License").with_link(address)),
        line(QuestionItem::new("Nothing").bold()),
        line(QuestionItem::new("License:").with_detail("none is named")),
    ];
    assert_eq!(question.items, expected);
    assert!(question.text.contains('4') && question.text.contains("Shop"), "{}", question.text);
}

/// Covers NUGET-067: the names of all packages stand in the sentence for an agent.
#[test]
fn demanding_packages_when_there_are_several_should_name_all() {
    // Act
    let names = demanding_packages(&[demand("Alpha", None), demand("Beta", None)]);

    // Assert
    assert_eq!(names, "Alpha 1.0.0, Beta 1.0.0");
}
