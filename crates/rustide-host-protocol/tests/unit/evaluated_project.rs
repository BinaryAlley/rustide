//! Unit tests for [`EvaluatedProject`].

use crate::{EvaluatedProject, ItemPattern, PackageReference, ProjectItem, RestoreFiles, StartTarget};

/// Covers STARTBAR-015.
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
        start_target: Some(StartTarget {
            command: "C:/Sample/bin/Debug/net10.0/Sample.App.exe".to_owned(),
            arguments: vec!["--urls".to_owned(), "http://localhost:5000".to_owned()],
            working_directory: "C:/Sample".to_owned(),
            is_console_program: true,
        }),
        restore: Some(RestoreFiles { folder: "C:/Sample/obj".to_owned(), inputs: vec!["C:/Sample/Sample.csproj".to_owned()], central_versions_file: None }),
        input_files: None,
        assembly_name: None,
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
            r#""frameworkReferences":["Microsoft.AspNetCore.App"],"analyzers":["C:/analyzers/Sample.Analyzer.dll"],"#,
            r#""startTarget":{"command":"C:/Sample/bin/Debug/net10.0/Sample.App.exe","arguments":["--urls","http://localhost:5000"],"#,
            r#""workingDirectory":"C:/Sample","isConsoleProgram":true},"#,
            r#""restore":{"folder":"C:/Sample/obj","inputs":["C:/Sample/Sample.csproj"]}}"#,
        )
    );
}

/// Covers COVERAGE-060: a host that names no assembly leaves the name unknown, and the name that it gives is read and written as `assemblyName`.
#[test]
fn deserialize_when_the_assembly_name_is_given_or_left_out_should_tell_known_from_unknown() {
    // Arrange
    let without = r#"{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"rootNamespace":null,"languageVersion":null,"items":[],"itemPatterns":[],"packageReferences":[],"projectReferences":[],"frameworkReferences":[],"analyzers":[],"startTarget":null,"restore":null}"#;
    let with = without.replace(r#""restore":null}"#, r#""restore":null,"assemblyName":"Sample.Library"}"#);

    // Act
    let unknown: EvaluatedProject = serde_json::from_str(without).expect("the project is valid");
    let known: EvaluatedProject = serde_json::from_str(&with).expect("the project is valid");

    // Assert
    assert_eq!(unknown.assembly_name, None);
    assert_eq!(known.assembly_name.as_deref(), Some("Sample.Library"));
    assert_eq!(serde_json::to_string(&known).expect("the project is written"), with);
}

/// Covers MCPOPTIONS-061: a host that does not say what the evaluation read leaves it unknown, and what it says is read and written as `inputFiles`.
#[test]
fn deserialize_when_the_input_files_are_given_or_left_out_should_tell_known_from_unknown() {
    // Arrange
    let without = concat!(
        r#"{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"rootNamespace":null,"#,
        r#""languageVersion":null,"items":[],"itemPatterns":[],"packageReferences":[],"projectReferences":[],"frameworkReferences":[],"#,
        r#""analyzers":[],"startTarget":null,"restore":null}"#,
    );
    let with = without.replace(r#""restore":null}"#, r#""restore":null,"inputFiles":["C:/Sample/shared.xml"]}"#);

    // Act
    let unknown: EvaluatedProject = serde_json::from_str(without).expect("the message is complete");
    let known: EvaluatedProject = serde_json::from_str(&with).expect("the message is complete");

    // Assert
    assert_eq!(unknown.input_files, None);
    assert_eq!(known.input_files, Some(vec!["C:/Sample/shared.xml".to_owned()]));
    assert_eq!(serde_json::to_string(&known).expect("a project always serializes"), with);
}

/// Covers STARTBAR-015.
#[test]
fn serialize_when_project_builds_no_program_should_produce_a_null_start_target() {
    // Arrange
    let project = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        items: Vec::new(),
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };

    // Act
    let json = serde_json::to_string(&project).expect("a project always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"#,
            r#""rootNamespace":null,"languageVersion":null,"#,
            r#""items":[],"itemPatterns":[],"#,
            r#""packageReferences":[],"projectReferences":[],"frameworkReferences":[],"analyzers":[],"startTarget":null,"restore":null}"#,
        )
    );
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<EvaluatedProject>(concat!(
        r#"{"isWebProject":false,"isTestProject":false,"isSdkStyle":true,"propertiesFolder":null,"targetFrameworks":[],"rootNamespace":null,"languageVersion":null,"#,
        r#""items":[],"itemPatterns":[],"#,
        r#""packageReferences":[],"projectReferences":[],"frameworkReferences":[],"analyzers":[],"startTarget":null,"restore":null,"extra":1}"#,
    ));

    // Assert
    let error = result.expect_err("a project with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers STARTBAR-015.
#[test]
fn deserialize_when_given_serialized_project_should_return_the_same_project() {
    // Arrange
    let project_without_start_target = EvaluatedProject {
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
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let project_with_start_target = EvaluatedProject {
        start_target: Some(StartTarget {
            command: "é/𝄞.exe".to_owned(),
            arguments: vec![String::new(), "a b".to_owned(), "\"é\"".to_owned()],
            working_directory: "é/𝄞".to_owned(),
            is_console_program: false,
        }),
        input_files: None,
        ..project_without_start_target.clone()
    };
    let cases = [("a project that builds no program", project_without_start_target), ("a project that builds a program", project_with_start_target)];

    for (case, project) in cases {
        let json = serde_json::to_string(&project).expect("a project always serializes");

        // Act
        let round_tripped: EvaluatedProject = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert_eq!(round_tripped, project, "case: {case}");
    }
}
