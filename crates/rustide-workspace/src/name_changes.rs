//! The [`NameChanges`] type.

/// What makes one list of configurations or platforms into another. Letter case does not make two names different, but a name in another letter case is written
/// anew.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NameChanges {
    /// The names that another one takes the place of, by their index in the old list, with the new name.
    pub replaced: Vec<(usize, String)>,
    /// The new names that take no other's place, each with the index in the old list of the name that it comes after, or `None` when it comes first.
    pub added: Vec<(Option<usize>, String)>,
    /// The names that are gone without another one in their place, by their index in the old list.
    pub gone: Vec<usize>,
}

impl NameChanges {
    /// Compares the lists `old` and `new`. A new name that stands where an old one is gone takes its place, as after renaming it.
    pub fn between(old: &[String], new: &[String]) -> Self {
        let is_kept = |index: usize| old.get(index).is_some_and(|name| contains(new, name));
        let mut changes = Self::default();
        let mut previous: Option<usize> = None;
        for name in new {
            if let Some(index) = old.iter().position(|known| known.eq_ignore_ascii_case(name)) {
                if old.get(index).is_some_and(|known| known != name) {
                    changes.replaced.push((index, name.clone()));
                }
                previous = Some(index);
                continue;
            }
            let next = previous.map_or(0, |index| index.saturating_add(1));
            if next < old.len() && !is_kept(next) && !changes.replaced.iter().any(|(index, _)| *index == next) {
                changes.replaced.push((next, name.clone()));
                previous = Some(next);
            } else {
                changes.added.push((previous, name.clone()));
            }
        }
        changes.gone = (0..old.len()).filter(|index| !is_kept(*index) && !changes.replaced.iter().any(|(replaced, _)| replaced == index)).collect();
        changes
    }

    /// Returns whether both lists have the same names.
    pub const fn is_empty(&self) -> bool {
        self.replaced.is_empty() && self.added.is_empty() && self.gone.is_empty()
    }

    /// Returns what `name`, one of the old list `old`, is called afterwards, or `None` when it is gone. Another name stays as it is.
    pub fn name_after<'name>(&'name self, old: &[String], name: &'name str) -> Option<&'name str> {
        let Some(index) = old.iter().position(|known| known.eq_ignore_ascii_case(name)) else { return Some(name) };
        if self.gone.contains(&index) {
            return None;
        }
        Some(self.replaced.iter().find(|(replaced, _)| *replaced == index).map_or(name, |(_, new)| new))
    }
}

/// Returns whether `names` holds `name`, ignoring letter case.
pub(crate) fn contains(names: &[String], name: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

#[cfg(test)]
#[path = "../tests/unit/name_changes.rs"]
mod tests;
