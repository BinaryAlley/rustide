//! Unit tests for [`EvaluatedProject`].

use crate::{EvaluatedProject, ItemPattern, PackageReference, ProjectItem};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let project = EvaluatedProject {
        is_web_project: true,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: Some("Properties".to_owned()),
        target_frameworks: vec!["net10.0".to_owned()],
        root_namespace: Some("Sample.App".to_owned()),
        language_version: Some("14.0".to_owned()),
        items: vec![ProjectItem { item_type: "None".to_owned(), path: "C:/Sample/appsettings.json".to_owned(), link: None, dependent_upon: None }],
        item_patterns: vec![ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: vec!["obj/**".to_owned()] }],
        package_references: vec![PackageReference { name: "Sample.Package".to_owned(), version: None }],
        project_references: vec!["C:/Sample.Library/Sample.Library.csproj".to_owned()],
        framework_references: vec!["Microsoft.AspNetCore.App".to_owned()],
        analyzers: vec!["C:/analyzers/Sample.Analyzer.dll".to_owned()],
    };

    // Act
    let json = serde_json::to_string(&project).expect("a project always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"isWebProject":true,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":"Properties","targetFrameworks":["net10.0"],"#,
            r#""rootNamespace":"Sample.App","languageVersion":"14.0","#,
            r#""items":[{"itemType":"None","path":"C:/Sample/appsettings.json","link":null,"dependentUpon":null}],"#,
            r#""itemPatterns":[{"itemType":"Compile","includes":["**/*.cs"],"excludes":["obj/**"]}],"#,
            r#""packageReferences":[{"name":"Sample.Package","version":null}],"projectReferences":["C:/Sample.Library/Sample.Library.csproj"],"#,
            r#""frameworkReferences":["Microsoft.AspNetCore.App"],"analyzers":["C:/analyzers/Sample.Analyzer.dll"]}"#,
        )
    );
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<EvaluatedProject>(concat!(
        r#"{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"rootNamespace":null,"languageVersion":null,"#,
        r#""items":[],"itemPatterns":[],"#,
        r#""packageReferences":[],"projectReferences":[],"frameworkReferences":[],"analyzers":[],"extra":1}"#,
    ));

    // Assert
    let error = result.expect_err("a project with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_project_should_return_the_same_project() {
    // Arrange
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: true,
        is_sdk_style: false,
        properties_folder: None,
        target_frameworks: vec!["net8.0".to_owned(), "net10.0".to_owned()],
        root_namespace: None,
        language_version: None,
        item_patterns: vec![ItemPattern { item_type: "None".to_owned(), includes: vec!["**/*".to_owned()], excludes: vec!["é/**".to_owned(), String::new()] }],
        items: vec![ProjectItem {
            item_type: "Compile".to_owned(),
            path: "é/𝄞.cs".to_owned(),
            link: Some("a".to_owned()),
            dependent_upon: Some("b".to_owned()),
        }],
        package_references: vec![PackageReference { name: "a".to_owned(), version: Some("[1.0,2.0)".to_owned()) }],
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
    };
    let json = serde_json::to_string(&project).expect("a project always serializes");

    // Act
    let round_tripped: EvaluatedProject = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, project);
}
