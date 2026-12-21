//! The [`FakeNavigationProvider`] type.

use std::{fmt, sync::Arc};

use rustide_text::TextSnapshot;

use crate::{BraceStructureProvider, NavigationOutline, StructureProvider, StructureRegion};

/// The function [`FakeNavigationProvider`] finds the navigation outline with.
type OutlineFunction = dyn Fn(&TextSnapshot) -> NavigationOutline + Send + Sync;

/// A [`StructureProvider`] whose navigation outline a test chooses with a function, and whose regions are those of the braces.
pub struct FakeNavigationProvider {
    /// Finds the outline of a snapshot.
    outline: Arc<OutlineFunction>,
}

impl FakeNavigationProvider {
    /// Creates a provider that finds the navigation outline with `outline`.
    pub fn new(outline: impl Fn(&TextSnapshot) -> NavigationOutline + Send + Sync + 'static) -> Self {
        Self { outline: Arc::new(outline) }
    }
}

impl fmt::Debug for FakeNavigationProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FakeNavigationProvider").finish_non_exhaustive()
    }
}

impl StructureProvider for FakeNavigationProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        BraceStructureProvider.regions(snapshot)
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        Some((self.outline)(snapshot))
    }
}
