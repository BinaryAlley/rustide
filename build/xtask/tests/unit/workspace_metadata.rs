//! Unit tests for [`WorkspaceMetadata`].

use crate::{WorkspaceMetadata, WorkspacePackage};

#[test]
fn from_json_when_output_lists_other_packages_should_keep_only_workspace_members() {
    // Act
    let result = WorkspaceMetadata::from_json(
        br#"{"packages":[{"name":"rustide-text","id":"text","dependencies":[],"features":{}},{"name":"serde","id":"serde","dependencies":[],"features":{}}],"workspace_members":["text"],"version":1}"#,
    );

    // Assert
    let metadata = result.expect("the output is valid");
    let names: Vec<&str> = metadata.packages().iter().map(WorkspacePackage::name).collect();
    assert_eq!(names, ["rustide-text"]);
}

#[test]
fn from_json_when_workspace_has_no_members_should_return_no_packages() {
    // Act
    let result = WorkspaceMetadata::from_json(br#"{"packages":[],"workspace_members":[]}"#);

    // Assert
    let metadata = result.expect("the output is valid");
    assert_eq!(metadata.packages(), []);
}

#[test]
fn from_json_when_output_is_not_cargo_metadata_should_fail() {
    // Arrange
    let cases: [&[u8]; 5] = [b"", b"not json", br#"{"packages":[]}"#, br#"{"packages":[{"name":"rustide-text"}],"workspace_members":[]}"#, b"\xFF\xFE"];

    for json in cases {
        // Act
        let result = WorkspaceMetadata::from_json(json);

        // Assert
        let error = result.expect_err("output that is not cargo metadata must be rejected");
        assert!(error.to_string().contains("cargo metadata"), "case: {json:?}, unexpected error: {error}");
    }
}

#[test]
fn contains_package_when_name_is_a_workspace_member_should_return_true() {
    // Arrange
    let metadata =
        WorkspaceMetadata::from_json(br#"{"packages":[{"name":"rustide-text","id":"text","dependencies":[],"features":{}}],"workspace_members":["text"]}"#)
            .expect("the output is valid");

    // Act
    let contains = metadata.contains_package("rustide-text");

    // Assert
    assert!(contains);
}

#[test]
fn contains_package_when_name_is_not_a_workspace_member_should_return_false() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[{"name":"rustide-text","id":"text","dependencies":[],"features":{}},{"name":"serde","id":"serde","dependencies":[],"features":{}}],"workspace_members":["text"]}"#,
    )
    .expect("the output is valid");

    // Act
    let contains = metadata.contains_package("serde");

    // Assert
    assert!(!contains);
}
