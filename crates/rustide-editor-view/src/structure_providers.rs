//! The structure provider extension point: [`register_structure_provider`] and the lookup of a file's provider.

use std::{fmt, path::Path, sync::Arc};

use gpui::{App, Global};
use rustide_editor::StructureProvider;

/// A structure provider and the files it serves.
#[derive(Clone)]
struct StructureProviderEntry {
    /// Returns whether the provider serves a file.
    can_handle: fn(&Path) -> bool,
    /// The provider.
    provider: Arc<dyn StructureProvider>,
}

impl fmt::Debug for StructureProviderEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StructureProviderEntry").finish_non_exhaustive()
    }
}

/// The registered structure providers, in the order they were registered.
#[derive(Debug, Default)]
struct StructureProviders(Vec<StructureProviderEntry>);

impl Global for StructureProviders {}

/// Registers `provider` for the files `can_handle` accepts. This is the whole structure provider extension point.
///
/// A language service contributes a provider for its languages; when a text editor opens a file, the last registered
/// provider whose `can_handle` accepts the path finds the file's regions, for the outlining glyphs and the structure
/// guides. The editor calls [`StructureProvider::regions`] on a background thread, a short while after the text last
/// changed, with a snapshot of the text; the regions it returns are moved through the edits made since, so a provider
/// may take its time. A provider must not keep the snapshot.
pub fn register_structure_provider(app: &mut App, can_handle: fn(&Path) -> bool, provider: Arc<dyn StructureProvider>) {
    app.default_global::<StructureProviders>().0.push(StructureProviderEntry { can_handle, provider });
}

/// Returns the provider for the file at `path`: the last registered one that serves it.
pub(crate) fn structure_provider_for(app: &App, path: &Path) -> Option<Arc<dyn StructureProvider>> {
    let providers = app.try_global::<StructureProviders>()?;
    providers.0.iter().rev().find(|entry| (entry.can_handle)(path)).map(|entry| Arc::clone(&entry.provider))
}

/// The file extensions of languages written with braces, which the brace structure provider serves until a language
/// service gives exact regions.
const BRACE_LANGUAGE_EXTENSIONS: [&str; 20] =
    ["cs", "csx", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "hxx", "java", "js", "jsx", "ts", "tsx", "json", "css", "scss", "go", "swift"];

/// Returns whether the file at `path` is in a language written with braces.
pub(crate) fn is_brace_language(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| BRACE_LANGUAGE_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(extension)))
}

#[cfg(test)]
#[path = "../tests/unit/structure_providers.rs"]
mod tests;
