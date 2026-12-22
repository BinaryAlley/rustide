//! The [`TestItemFixture`] type.

use std::path::PathBuf;

use rustide_testkit::{DeterministicRandom, Override};

use crate::TestItem;

/// The frameworks a test project is built for in these tests.
const FRAMEWORKS: [&str; 2] = ["net10.0", "net11.0"];

/// Creates [`TestItem`] values for tests, as a test project reports them. No file they name exists.
#[derive(Debug, Default)]
pub struct TestItemFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
    /// The number in the identifier of the next test when its identifier is random. Each fixture counts on its own.
    next_identifier: u64,
}

impl TestItemFixture {
    /// Creates a test with every field random.
    pub fn create(&mut self) -> TestItem {
        self.create_with(TestItemOverrides::default())
    }

    /// Creates a test from the values pinned in `overrides`, and random values for the rest.
    pub fn create_with(&mut self, overrides: TestItemOverrides) -> TestItem {
        let project_path = overrides.project_path.resolve(|| {
            let name = self.random.identifier(1..=12);
            PathBuf::from(format!("/shop/{name}/{name}.csproj"))
        });
        let target_framework = overrides.target_framework.resolve(|| FRAMEWORKS.get(self.random.usize_in(0..=1)).copied().unwrap_or("net11.0").to_owned());
        let identifier = overrides.identifier.resolve(|| {
            self.next_identifier = self.next_identifier.saturating_add(1);
            format!("test-{}", self.next_identifier)
        });
        let namespace_name = overrides.namespace_name.resolve(|| self.optional(|random| random.identifier(1..=12)));
        let class_name = overrides.class_name.resolve(|| self.optional(|random| random.identifier(1..=12)));
        let method_name = overrides.method_name.resolve(|| self.optional(|random| random.identifier(1..=12)));
        let name = overrides.name.resolve(|| method_name.clone().unwrap_or_else(|| self.random.identifier(1..=12)));
        let fully_qualified_name = overrides.fully_qualified_name.resolve(|| {
            let parts = [namespace_name.as_deref(), class_name.as_deref(), Some(method_name.as_deref().unwrap_or(&name))];
            parts.into_iter().flatten().collect::<Vec<_>>().join(".")
        });
        let source = overrides.source.resolve(|| {
            self.optional(|random| {
                let path = PathBuf::from(format!("/shop/{}.cs", random.identifier(1..=12)));
                (path, u32::try_from(random.usize_in(1..=5_000)).unwrap_or(u32::MAX))
            })
        });
        let traits = overrides.traits.resolve(|| {
            let count = self.random.usize_in(0..=2);
            (0..count).map(|_| (self.random.identifier(1..=8), self.random.identifier(1..=8))).collect()
        });
        TestItem { project_path, target_framework, identifier, fully_qualified_name, name, namespace_name, class_name, method_name, source, traits }
    }

    /// Creates `count` tests with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<TestItem> {
        (0..count).map(|_| self.create()).collect()
    }

    /// Returns what `create` makes, or nothing, each half of the time.
    fn optional<T>(&mut self, create: impl FnOnce(&mut DeterministicRandom) -> T) -> Option<T> {
        (self.random.usize_in(0..=1) == 1).then(|| create(&mut self.random))
    }
}

/// The values to pin when [`TestItemFixture::create_with`] creates a [`TestItem`]. Every field left at [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct TestItemOverrides {
    /// The path of the project file.
    pub project_path: Override<PathBuf>,
    /// The framework the project was built for.
    pub target_framework: Override<String>,
    /// What names the test within its project and framework.
    pub identifier: Override<String>,
    /// The name with namespace, class and method.
    pub fully_qualified_name: Override<String>,
    /// The name the list shows.
    pub name: Override<String>,
    /// The namespace of the test's class.
    pub namespace_name: Override<Option<String>>,
    /// The class of the test.
    pub class_name: Override<Option<String>>,
    /// The method of the test.
    pub method_name: Override<Option<String>>,
    /// The file and the line of the method.
    pub source: Override<Option<(PathBuf, u32)>>,
    /// The traits of the test.
    pub traits: Override<Vec<(String, String)>>,
}
