//! The [`ConfigurationRenames`] type.

/// What happened to the configurations and platforms of a solution or project since its file was read or written last. What belongs to a name goes with it when
/// it is renamed (BUILDCONFIG-055), and the names before and after alone do not tell a renaming from a removal and an addition, or that two have swapped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigurationRenames {
    /// What happened to the configurations.
    pub configurations: NameRenames,
    /// What happened to the platforms.
    pub platforms: NameRenames,
}

impl ConfigurationRenames {
    /// Returns whether no name is another one now.
    pub fn is_empty(&self) -> bool {
        self.configurations.renamed().next().is_none() && self.platforms.renamed().next().is_none()
    }

    /// Returns what has happened since `saved`, which was this at the time when the file was written.
    #[must_use]
    pub fn since(&self, saved: &Self) -> Self {
        Self { configurations: self.configurations.since(&saved.configurations), platforms: self.platforms.since(&saved.platforms) }
    }
}

/// What happened to a list of names since the file with them was read or written last. Letter case does not make two names different.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NameRenames {
    /// The names of the file that something happened to, each with what it is called now, or `None` when it is gone. A name that was added has an entry
    /// without a new name too, since the same name in the file does not mean it.
    moved: Vec<(String, Option<String>)>,
}

impl NameRenames {
    /// Takes in that `name` was added.
    pub fn add(&mut self, name: &str) {
        if !self.is_known(name) {
            self.moved.push((name.to_owned(), None));
        }
    }

    /// Takes in that `name` was removed.
    pub fn remove(&mut self, name: &str) {
        self.set(name, None);
    }

    /// Takes in that `old` was renamed to `new`.
    pub fn rename(&mut self, old: &str, new: &str) {
        self.set(old, Some(new));
    }

    /// Returns what the name `old` of the file is called now, or `None` when it was not renamed.
    pub fn new_name(&self, old: &str) -> Option<&str> {
        self.renamed().find(|(known, _)| known.eq_ignore_ascii_case(old)).map(|(_, new)| new)
    }

    /// Returns the names of the file that were renamed, each with its new name.
    pub fn renamed(&self) -> impl Iterator<Item = (&str, &str)> {
        self.moved.iter().filter_map(|(old, new)| new.as_deref().filter(|new| new != old).map(|new| (old.as_str(), new)))
    }

    /// Returns what has happened since `saved`, which was this at the time when the file was written.
    fn since(&self, saved: &Self) -> Self {
        let later = self.moved.iter().filter_map(|(old, new)| match saved.moved.iter().find(|(known, _)| known.eq_ignore_ascii_case(old)) {
            Some((_, Some(written))) => (Some(written) != new.as_ref()).then(|| (written.clone(), new.clone())),
            Some((_, None)) => None,
            None => Some((old.clone(), new.clone())),
        });
        Self { moved: later.collect() }
    }

    /// Takes in that `name`, as it is called now, is called `new` from now on, or is gone.
    fn set(&mut self, name: &str, new: Option<&str>) {
        let new = new.map(str::to_owned);
        if let Some((_, current)) = self.moved.iter_mut().find(|(_, current)| current.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(name))) {
            *current = new;
        } else if !self.is_known(name) {
            self.moved.push((name.to_owned(), new));
        }
    }

    /// Returns whether something has happened to the name `name` of the file.
    fn is_known(&self, name: &str) -> bool {
        self.moved.iter().any(|(old, _)| old.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
#[path = "../tests/unit/name_renames.rs"]
mod tests;
