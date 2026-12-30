//! The [`MethodTests`] and [`MethodTest`] types: the tests of each method, for the parts of the reference hints (TESTEXP-080, TESTEXP-081).

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use rustide_platform::is_same_path;
use rustide_user_interface::{FileAccess, HintedDeclaration};

use crate::{TestItem, TestState, result_text::ResultTexts, test_place::without_type_parameters};

/// A test, or a case of one, with what its last run left.
#[derive(Debug, Clone)]
pub(crate) struct MethodTest {
    /// The test.
    pub(crate) item: Arc<TestItem>,
    /// The key of its row in the Test Explorer.
    pub(crate) key: u64,
    /// The state of its last result, whether that is outdated or not.
    pub(crate) state: TestState,
    /// How long it took, if it has a result.
    pub(crate) duration_microseconds: Option<u64>,
    /// The texts of its result, if it has one.
    pub(crate) texts: Option<Arc<ResultTexts>>,
}

impl MethodTest {
    /// Returns the message of a failed test or the reason of a skipped one, as far as it is kept.
    pub(crate) fn message(&self) -> Option<&str> {
        self.texts.as_ref()?.message.as_ref().map(|message| message.text.as_ref())
    }

    /// Returns whether `access` lets its project and its source be read (TESTEXP-084).
    pub(crate) fn is_told_to(&self, access: &FileAccess) -> bool {
        access.check(&self.item.project_path, None).is_ok() && self.item.source.as_ref().is_none_or(|(path, _)| access.check(path, None).is_ok())
    }
}

/// Where the tests of each method are among all tests, by the full name of the method. It is made off the user interface thread when tests come or go.
#[derive(Debug, Clone, Default)]
pub(crate) struct MethodPlaces {
    /// The places, by the name of the type and the method, with dots and without type parameters.
    places: Arc<HashMap<String, Vec<usize>>>,
    /// The files of the projects that have tests, each once and in order.
    projects: Arc<[PathBuf]>,
}

impl MethodPlaces {
    /// Creates the places of `tests`, each with the full name of its type if it is in one.
    pub(crate) fn new<'test>(tests: impl Iterator<Item = (&'test TestItem, Option<String>)>) -> Self {
        let mut places: HashMap<String, Vec<usize>> = HashMap::new();
        let mut projects: HashSet<&PathBuf> = HashSet::new();
        for (place, (item, type_name)) in tests.enumerate() {
            projects.insert(&item.project_path);
            if let Some((type_name, method_name)) = type_name.zip(item.method_name.as_deref()) {
                places.entry(full_name(&type_name, method_name)).or_default().push(place);
            }
        }
        let mut sorted: Vec<PathBuf> = projects.into_iter().cloned().collect();
        sorted.sort_unstable();
        Self { places: Arc::new(places), projects: Arc::from(sorted) }
    }
}

/// The tests of each method as they were at one moment. A clone shares them.
#[derive(Debug, Clone, Default)]
pub(crate) struct MethodTests {
    /// Where the tests of each method are in `tests`.
    methods: MethodPlaces,
    /// All tests.
    tests: Arc<[MethodTest]>,
}

impl MethodTests {
    /// Creates the tests `tests`, which are where `methods` says.
    pub(crate) fn new(methods: MethodPlaces, tests: Vec<MethodTest>) -> Self {
        Self { methods, tests: Arc::from(tests) }
    }

    /// Returns the files of the projects that have tests.
    pub(crate) fn projects(&self) -> Arc<[PathBuf]> {
        Arc::clone(&self.methods.projects)
    }

    /// Returns the tests and cases that the method `declaration` is. Where tests of several projects have its name, those whose source is its file count alone,
    /// if there are any (TESTEXP-080).
    pub(crate) fn at(&self, declaration: &HintedDeclaration) -> Vec<&MethodTest> {
        let named: Vec<&MethodTest> = self.of_method(&full_name(&without_type_parameters(&declaration.type_name), &declaration.member_name)).collect();
        let is_here = |test: &&MethodTest| test.item.source.as_ref().is_some_and(|(path, _)| is_same_path(path, &declaration.path));
        if named.iter().any(is_here) { named.into_iter().filter(is_here).collect() } else { named }
    }

    /// Returns the tests and cases that use the member `declaration` in their own body (TESTEXP-081).
    pub(crate) fn that_call(&self, declaration: &HintedDeclaration) -> Vec<&MethodTest> {
        let of_caller = |(project, name): (&PathBuf, String)| {
            let is_in_project = move |test: &&MethodTest| is_same_path(&test.item.project_path, project);
            self.of_method(&name).filter(is_in_project).collect::<Vec<_>>()
        };
        declaration.callers.iter().map(|caller| (&caller.project_path, full_name(&caller.type_name, &caller.method_name))).flat_map(of_caller).collect()
    }

    /// Returns the tests of the method with the full name `name`.
    fn of_method(&self, name: &str) -> impl Iterator<Item = &MethodTest> {
        self.methods.places.get(name).into_iter().flatten().filter_map(|place| self.tests.get(*place))
    }
}

/// Returns the full name of the method `method_name` of the type `type_name`.
fn full_name(type_name: &str, method_name: &str) -> String {
    format!("{type_name}.{method_name}")
}

/// Returns the state that several tests have together, that of the worst (TESTEXP-080).
pub(crate) fn worst_state<'test>(tests: impl IntoIterator<Item = &'test MethodTest>) -> TestState {
    tests.into_iter().map(|test| test.state).min().unwrap_or(TestState::NotRun)
}

#[cfg(test)]
#[path = "../tests/unit/method_tests.rs"]
mod tests;
