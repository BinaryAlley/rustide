//! Unit tests for [`MethodTests`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_language::CallingMethod;
use rustide_text::LineIndex;
use rustide_user_interface::HintedDeclaration;

use crate::{
    TestItem, TestState,
    method_tests::{MethodPlaces, MethodTest, MethodTests, worst_state},
};

/// The project of the tests.
const PROJECT: &str = "/shop/Shop.Tests/Shop.Tests.csproj";

/// Another project with tests.
const OTHER_PROJECT: &str = "/shop/Shop.More/Shop.More.csproj";

/// Returns a test of the method `method` of the class `CartTests` in `project`, whose source is `file`.
fn test_in(project: &str, method: &str, file: &str) -> TestItem {
    TestItem {
        project_path: PathBuf::from(project),
        target_framework: "net10.0".to_owned(),
        identifier: format!("{project}-{method}-{file}"),
        fully_qualified_name: format!("Shop.CartTests.{method}"),
        name: method.to_owned(),
        namespace_name: Some("Shop".to_owned()),
        class_name: Some("CartTests".to_owned()),
        method_name: Some(method.to_owned()),
        source: Some((PathBuf::from(file), 7)),
        traits: Vec::new(),
    }
}

/// Returns `items` as the tests of the class `Shop.CartTests`, each with the state beside it.
fn tests_of(items: Vec<(TestItem, TestState)>) -> MethodTests {
    let places = MethodPlaces::new(items.iter().map(|(item, _)| (item, Some("Shop.CartTests".to_owned()))));
    let test = |(key, (item, state)): (u64, (TestItem, TestState))| MethodTest { item: Arc::new(item), key, state, duration_microseconds: None, texts: None };
    MethodTests::new(places, (0..).zip(items).map(test).collect())
}

/// Returns the member `member` of the type `type_name` in `file` with `callers`.
fn declaration(type_name: &str, member: &str, file: &str, callers: Vec<CallingMethod>) -> HintedDeclaration {
    HintedDeclaration {
        path: Arc::from(Path::new(file)),
        line: LineIndex::new(3),
        type_name: type_name.to_owned(),
        member_name: member.to_owned(),
        callers: Arc::from(callers),
    }
}

/// Returns the method `method` of `Shop.CartTests` in `project` as one that uses a member.
fn caller(project: &str, method: &str) -> CallingMethod {
    CallingMethod { project_path: PathBuf::from(project), type_name: "Shop.CartTests".to_owned(), method_name: method.to_owned() }
}

/// Returns the row keys of `tests`.
fn keys(tests: &[&MethodTest]) -> Vec<u64> {
    tests.iter().map(|test| test.key).collect()
}

/// Covers TESTEXP-080: a method has its own cases, and a type may have type parameters.
#[test]
fn at_when_a_method_has_cases_should_return_them_all() {
    // Arrange
    let items = ["Adds", "Removes", "Adds"].map(|method| (test_in(PROJECT, method, "/shop/CartTests.cs"), TestState::Passed));
    let tests = tests_of(items.into());

    // Act
    let found = tests.at(&declaration("Shop.CartTests<T>", "Adds", "/shop/CartTests.cs", Vec::new()));
    let unknown = tests.at(&declaration("Shop.CartTests", "Counts", "/shop/CartTests.cs", Vec::new()));

    // Assert
    assert_eq!((keys(&found), keys(&unknown)), (vec![0, 2], Vec::new()));
}

/// Covers TESTEXP-080: where tests of several projects have the same name, those of this file count alone, if there are any.
#[test]
fn at_when_several_projects_have_the_name_should_prefer_the_tests_of_the_file() {
    // Arrange
    let tests =
        tests_of(vec![(test_in(PROJECT, "Adds", "/shop/One.cs"), TestState::Passed), (test_in(OTHER_PROJECT, "Adds", "/shop/Two.cs"), TestState::Failed)]);

    // Act
    let of_file = tests.at(&declaration("Shop.CartTests", "Adds", "/shop/Two.cs", Vec::new()));
    let of_neither = tests.at(&declaration("Shop.CartTests", "Adds", "/shop/Three.cs", Vec::new()));

    // Assert
    assert_eq!((keys(&of_file), keys(&of_neither)), (vec![1], vec![0, 1]));
}

/// Covers TESTEXP-081: the tests are those of the callers, in the project of each caller, and a caller that is no test has none.
#[test]
fn that_call_when_callers_are_tests_should_return_the_tests_of_their_project() {
    // Arrange
    let tests = tests_of(vec![
        (test_in(PROJECT, "Adds", "/shop/One.cs"), TestState::Passed),
        (test_in(OTHER_PROJECT, "Adds", "/shop/Two.cs"), TestState::Failed),
        (test_in(PROJECT, "Removes", "/shop/One.cs"), TestState::Passed),
    ]);
    let callers = vec![caller(PROJECT, "Adds"), caller(PROJECT, "Helper")];

    // Act
    let found = tests.that_call(&declaration("Shop.Cart", "Add", "/shop/Cart.cs", callers));
    let without_callers = tests.that_call(&declaration("Shop.Cart", "Add", "/shop/Cart.cs", Vec::new()));

    // Assert
    assert_eq!((keys(&found), without_callers.len()), (vec![0], 0));
}

/// Covers TESTEXP-081: the projects that callers are looked for in are named once each.
#[test]
fn projects_when_tests_share_a_project_should_name_it_once() {
    // Arrange
    let items = [PROJECT, OTHER_PROJECT, PROJECT].map(|project| (test_in(project, "Adds", "/shop/One.cs"), TestState::NotRun));

    // Act
    let projects = tests_of(items.into()).projects();

    // Assert
    assert_eq!(projects.as_ref(), [PathBuf::from(OTHER_PROJECT), PathBuf::from(PROJECT)]);
}

/// Covers TESTEXP-080: failed is worse than skipped, that than passed, and that than not run.
#[test]
fn worst_state_when_tests_differ_should_return_the_worst() {
    let worst_first = [TestState::Failed, TestState::Skipped, TestState::Passed, TestState::NotRun];
    for (index, expected) in worst_first.into_iter().enumerate() {
        // Arrange
        let states = worst_first.into_iter().skip(index).rev();
        let tests = tests_of(states.map(|state| (test_in(PROJECT, "Adds", "/shop/One.cs"), state)).collect());

        // Act
        let worst = worst_state(tests.at(&declaration("Shop.CartTests", "Adds", "/shop/One.cs", Vec::new())));

        // Assert
        assert_eq!(worst, expected);
    }
}
