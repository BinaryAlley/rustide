//! The [`LayerViolation`] type.

use std::fmt;

use crate::{CrateRole, Layer, PackageDependency, WorkspaceMetadata, WorkspacePackage};

/// The feature behind which a crate may depend on the test support crate.
const FIXTURES_FEATURE: &str = "fixtures";

/// A way in which the workspace's crate graph breaks the layer table of AGENTS.md rule 21.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerViolation {
    /// A workspace crate is missing from the layer table.
    UnlistedCrate {
        /// The name of the crate.
        crate_name: String,
    },
    /// A crate depends on a crate in a higher layer.
    HigherLayerDependency {
        /// The name of the crate that declares the dependency.
        crate_name: String,
        /// The layer of that crate.
        crate_layer: Layer,
        /// The name of the crate depended on.
        dependency_name: String,
        /// The layer of the crate depended on.
        dependency_layer: Layer,
    },
    /// A feature crate depends on a feature crate.
    FeatureDependency {
        /// The name of the feature crate that declares the dependency.
        crate_name: String,
        /// The name of the feature crate depended on.
        dependency_name: String,
    },
    /// A crate depends on the test support crate outside its dev-dependencies and its `fixtures` feature.
    TestSupportOutsideFixtures {
        /// The name of the crate that declares the dependency.
        crate_name: String,
        /// The name of the test support crate.
        dependency_name: String,
    },
    /// A crate depends on the build tooling.
    DependencyOnBuildTooling {
        /// The name of the crate that declares the dependency.
        crate_name: String,
        /// The name of the build tooling crate.
        dependency_name: String,
    },
}

impl fmt::Display for LayerViolation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnlistedCrate { crate_name } => write!(formatter, "{crate_name} is not in the layer table"),
            Self::HigherLayerDependency { crate_name, crate_layer, dependency_name, dependency_layer } => {
                write!(formatter, "{crate_name} ({crate_layer}) depends on {dependency_name} ({dependency_layer}), a higher layer")
            }
            Self::FeatureDependency { crate_name, dependency_name } => {
                write!(formatter, "the feature crate {crate_name} depends on the feature crate {dependency_name}")
            }
            Self::TestSupportOutsideFixtures { crate_name, dependency_name } => {
                write!(formatter, "{crate_name} depends on {dependency_name} outside its dev-dependencies and its `{FIXTURES_FEATURE}` feature")
            }
            Self::DependencyOnBuildTooling { crate_name, dependency_name } => write!(formatter, "{crate_name} depends on the build tooling {dependency_name}"),
        }
    }
}

/// Returns every way in which the crates in `metadata` break the layer table, in the order the crates and their dependencies are listed.
///
/// Dependencies on crates outside the workspace are not checked, and neither is a crate's dev-dependency on itself, with which its integration tests use its
/// own fixtures: it is no dependency on another crate. A dependency on a workspace crate missing from the table is reported once, as that crate being
/// unlisted.
pub fn find_layer_violations(metadata: &WorkspaceMetadata) -> Vec<LayerViolation> {
    let mut violations = Vec::new();
    for package in metadata.packages() {
        let Some(crate_role) = CrateRole::of_crate(package.name()) else {
            violations.push(LayerViolation::UnlistedCrate { crate_name: package.name().to_owned() });
            continue;
        };
        let is_checked = |dependency: &&PackageDependency| {
            let is_on_itself_for_tests = dependency.is_development() && dependency.name() == package.name();
            metadata.contains_package(dependency.name()) && !is_on_itself_for_tests
        };
        for dependency in package.dependencies().iter().filter(is_checked) {
            if let Some(dependency_role) = CrateRole::of_crate(dependency.name())
                && let Some(violation) = check_dependency(package, crate_role, dependency, dependency_role)
            {
                violations.push(violation);
            }
        }
    }
    violations
}

/// Returns how the dependency of `package` on `dependency` breaks the layer table, if it does.
fn check_dependency(package: &WorkspacePackage, crate_role: CrateRole, dependency: &PackageDependency, dependency_role: CrateRole) -> Option<LayerViolation> {
    let crate_name = package.name().to_owned();
    let dependency_name = dependency.name().to_owned();
    match (crate_role, dependency_role) {
        (_, CrateRole::BuildTooling) => Some(LayerViolation::DependencyOnBuildTooling { crate_name, dependency_name }),
        (_, CrateRole::TestSupport) => {
            let is_allowed =
                dependency.is_development() || (dependency.is_optional() && package.feature_enables_dependency(FIXTURES_FEATURE, dependency.name()));
            (!is_allowed).then_some(LayerViolation::TestSupportOutsideFixtures { crate_name, dependency_name })
        }
        (CrateRole::Layered(Layer::Features), CrateRole::Layered(Layer::Features)) => Some(LayerViolation::FeatureDependency { crate_name, dependency_name }),
        (CrateRole::Layered(crate_layer), CrateRole::Layered(dependency_layer)) => {
            (dependency_layer > crate_layer).then_some(LayerViolation::HigherLayerDependency { crate_name, crate_layer, dependency_name, dependency_layer })
        }
        (CrateRole::TestSupport | CrateRole::BuildTooling, CrateRole::Layered(_)) => None,
    }
}
