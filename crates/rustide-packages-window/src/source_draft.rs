//! The [`SourceDraft`] type.

use std::collections::BTreeSet;

use rustide_workspace::{ConfiguredMapping, ConfiguredSource, MoveDirection, NugetChange, NugetFiles, told_address};

/// The name that a new source has until the user gives it another one.
const NEW_NAME: &str = "Package source";

/// Returns the name of `source` as it is shown and told. A name can be an address, which can have an account and a key in it (NUGET-061).
pub(crate) fn told_name(source: &ConfiguredSource) -> String {
    told_address(source.name())
}

/// What the pages of the options window about the NuGet configuration files show, and what the user has changed there and not confirmed yet (OPTNUGET-010).
#[derive(Debug, Default)]
pub(crate) struct SourceDraft {
    /// The files as they were read.
    before: Option<NugetFiles>,
    /// The files with the changes.
    files: Option<NugetFiles>,
    /// Why the files could not be read.
    trouble: Option<String>,
    /// The name of the selected source.
    selected: Option<String>,
    /// Whether the boxes hold a source that is not in the list yet.
    is_new: bool,
    /// What stands in the box for the name.
    name: String,
    /// What stands in the box for the address.
    address: String,
    /// What was wrong with the two when they were to be taken over.
    source_message: Option<String>,
    /// The number of the selected configuration file.
    file: Option<usize>,
    /// The pattern of the selected mapping.
    mapping: Option<String>,
    /// What stands in the box for the pattern.
    pattern: String,
    /// The names of the sources that are ticked for it.
    ticked: BTreeSet<String>,
    /// The selected one among all sources there.
    marked: Option<String>,
    /// What was wrong with them when they were to be taken over.
    mapping_message: Option<String>,
}

impl SourceDraft {
    /// Takes the files that were read, or why they could not be, and selects the first source.
    pub(crate) fn take(&mut self, read: Result<NugetFiles, String>) {
        *self = Self::default();
        match read {
            Ok(files) => {
                self.before = Some(files.clone());
                self.files = Some(files);
                let first = self.sources().into_iter().find(|source| !source.is_machine_wide());
                self.show_source(first.as_ref());
            }
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    /// Returns the files with the changes, once they were read.
    pub(crate) const fn files(&self) -> Option<&NugetFiles> {
        self.files.as_ref()
    }

    /// Returns why there are no files.
    pub(crate) fn trouble(&self) -> Option<&str> {
        self.trouble.as_deref()
    }

    /// Returns the files before and after the changes, when there are any changes.
    pub(crate) fn changed(self) -> Option<(NugetFiles, NugetFiles)> {
        self.before.zip(self.files).filter(|(before, after)| before != after)
    }

    /// Returns the sources.
    pub(crate) fn sources(&self) -> Vec<ConfiguredSource> {
        self.files.as_ref().map_or_else(Vec::new, NugetFiles::sources)
    }

    /// Returns the mappings.
    pub(crate) fn mappings(&self) -> Vec<ConfiguredMapping> {
        self.files.as_ref().map_or_else(Vec::new, NugetFiles::mappings)
    }

    /// Returns the selected source.
    pub(crate) fn source(&self) -> Option<ConfiguredSource> {
        self.sources().into_iter().find(|source| Some(source.name()) == self.selected.as_deref())
    }

    /// Returns the name and the address in the boxes.
    pub(crate) fn source_texts(&self) -> (&str, &str) {
        (&self.name, &self.address)
    }

    /// Returns what was wrong with the name and the address.
    pub(crate) fn source_message(&self) -> Option<&str> {
        self.source_message.as_deref()
    }

    /// Returns whether the boxes can be changed: for a new source, and for one that is not of the whole computer.
    pub(crate) fn can_edit_source(&self) -> bool {
        self.is_new || self.source().is_some_and(|source| !source.is_machine_wide())
    }

    /// Returns whether a source can be added now.
    pub(crate) const fn can_add_source(&self) -> bool {
        self.files.is_some() && !self.is_new
    }

    /// Returns whether the boxes hold something that the list does not have.
    pub(crate) fn has_typed_source(&self) -> bool {
        self.is_new
            || self.source().is_some_and(|source| !source.is_machine_wide() && (told_name(&source) != self.name || source.shown_address() != self.address))
    }

    /// Returns whether the selected source can move in `direction`.
    pub(crate) fn can_move_source(&self, direction: MoveDirection) -> bool {
        self.move_of_source(direction).is_some_and(|change| self.files.as_ref().is_some_and(|files| files.with_change(&change).is_ok()))
    }

    /// Selects the source that is shown as `name`, after what stands in the boxes was taken over.
    ///
    /// # Errors
    ///
    /// Returns what is wrong in the boxes, or that there is no such source.
    pub(crate) fn select_source(&mut self, name: &str) -> Result<(), String> {
        if !self.is_new && self.source().is_some_and(|source| told_name(&source) == name) {
            return Ok(());
        }
        self.settle_source()?;
        let source = self.shown_as(name)?;
        self.show_source(Some(&source));
        Ok(())
    }

    /// Changes the name in its box.
    pub(crate) fn type_name(&mut self, text: &str) {
        text.clone_into(&mut self.name);
        self.source_message = None;
    }

    /// Changes the address in its box.
    pub(crate) fn type_address(&mut self, text: &str) {
        text.clone_into(&mut self.address);
        self.source_message = None;
    }

    /// Empties the boxes for a new source, which is in the list once they are taken over (OPTNUGET-014).
    ///
    /// # Errors
    ///
    /// Returns what is wrong in the boxes now.
    pub(crate) fn begin_source(&mut self) -> Result<(), String> {
        self.settle_source()?;
        let sources = self.sources();
        let is_free = |name: &String| sources.iter().all(|source| !source.name().eq_ignore_ascii_case(name));
        let numbered = (2..=sources.len().saturating_add(2)).map(|number| format!("{NEW_NAME} {number}"));
        self.show_source(None);
        self.name = [NEW_NAME.to_owned()].into_iter().chain(numbered).find(is_free).unwrap_or_default();
        self.is_new = true;
        Ok(())
    }

    /// Takes the name and the address in the boxes over: Update (OPTNUGET-015).
    ///
    /// # Errors
    ///
    /// Returns what is wrong with them, which also stands below the boxes from then on.
    pub(crate) fn take_source(&mut self) -> Result<(), String> {
        let change = match (self.is_new, self.source()) {
            (true, _) => NugetChange::Add { name: self.name.clone(), address: self.address.clone() },
            (false, Some(source)) => {
                let new_name = if told_name(&source) == self.name { source.name().to_owned() } else { self.name.clone() };
                NugetChange::Change { name: source.name().to_owned(), new_name, address: Some(self.address.clone()) }
            }
            (false, None) => return Err("No source is selected.".to_owned()),
        };
        if let Err(message) = self.change(&change) {
            self.source_message = Some(message.clone());
            return Err(message);
        }
        let taken = self.shown_as(self.name.trim()).ok();
        self.show_source(taken.as_ref());
        Ok(())
    }

    /// Takes the selected source out, or gives a new one up (OPTNUGET-016).
    ///
    /// # Errors
    ///
    /// Returns why it stays.
    pub(crate) fn remove_source(&mut self) -> Result<(), String> {
        let own = |draft: &Self| draft.sources().into_iter().filter(|source| !source.is_machine_wide()).collect::<Vec<_>>();
        let place = own(self).iter().position(|source| Some(source.name()) == self.selected.as_deref());
        if !self.is_new {
            let name = self.selected.clone().ok_or("No source is selected.")?;
            self.change(&NugetChange::Remove { name })?;
        }
        let left = own(self);
        let next = left.get(place.unwrap_or(0)).or_else(|| left.last());
        self.show_source(next);
        Ok(())
    }

    /// Switches the source that is shown as `name` on when it is off, and off when it is on (OPTNUGET-017).
    ///
    /// # Errors
    ///
    /// Returns why it stays as it is.
    pub(crate) fn switch_source(&mut self, name: &str) -> Result<(), String> {
        let source = self.shown_as(name)?;
        self.change(&NugetChange::Switch { name: source.name().to_owned(), is_enabled: !source.is_enabled() })
    }

    /// Moves the selected source (OPTNUGET-018).
    ///
    /// # Errors
    ///
    /// Returns why it stays where it is.
    pub(crate) fn move_source(&mut self, direction: MoveDirection) -> Result<(), String> {
        let change = self.move_of_source(direction).ok_or("No source is selected.")?;
        self.change(&change)
    }

    /// Returns the number of the selected configuration file.
    pub(crate) const fn file(&self) -> Option<usize> {
        self.file
    }

    /// Selects the configuration file number `file`.
    pub(crate) const fn select_file(&mut self, file: usize) {
        self.file = Some(file);
    }

    /// Returns the pattern of the selected mapping.
    pub(crate) fn mapping(&self) -> Option<&str> {
        self.mapping.as_deref()
    }

    /// Returns the pattern in its box.
    pub(crate) fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Returns whether the source `name` is ticked for the pattern in the box.
    pub(crate) fn is_ticked(&self, name: &str) -> bool {
        self.ticked.contains(name)
    }

    /// Returns the selected one among the sources for the pattern.
    pub(crate) fn marked(&self) -> Option<&str> {
        self.marked.as_deref()
    }

    /// Returns what was wrong with the pattern and its sources.
    pub(crate) fn mapping_message(&self) -> Option<&str> {
        self.mapping_message.as_deref()
    }

    /// Returns whether the box and the ticks below it say something that the list does not have.
    pub(crate) fn has_typed_mapping(&self) -> bool {
        let says_the_same =
            |mapping: &ConfiguredMapping| mapping.pattern == self.pattern && mapping.sources.iter().cloned().collect::<BTreeSet<_>>() == self.ticked;
        !self.pattern.is_empty() && !self.mappings().iter().any(says_the_same)
    }

    /// Selects the mapping with `pattern`, which fills the box and the ticks below it, after what stands there was taken over.
    ///
    /// # Errors
    ///
    /// Returns what is wrong there, or that there is no such pattern.
    pub(crate) fn select_mapping(&mut self, pattern: &str) -> Result<(), String> {
        if self.mapping.as_deref() == Some(pattern) {
            return Ok(());
        }
        self.settle_mapping()?;
        let mapping = self.mappings().into_iter().find(|mapping| mapping.pattern == pattern).ok_or("The mapping does not have this pattern.")?;
        self.show_mapping(Some(mapping));
        Ok(())
    }

    /// Changes the pattern in its box.
    pub(crate) fn type_pattern(&mut self, text: &str) {
        text.clone_into(&mut self.pattern);
        self.mapping_message = None;
    }

    /// Selects a row among the sources for the pattern.
    pub(crate) fn mark(&mut self, name: &str) {
        self.marked = Some(name.to_owned());
    }

    /// Ticks the source that is shown as `name` for the pattern, or takes the tick away.
    ///
    /// # Errors
    ///
    /// Returns that there is no such source.
    pub(crate) fn tick(&mut self, name: &str) -> Result<(), String> {
        let source = self.shown_as(name)?;
        if !self.ticked.remove(source.name()) {
            self.ticked.insert(source.name().to_owned());
        }
        self.mapping_message = None;
        Ok(())
    }

    /// Takes the pattern and its sources over: Add. A pattern that is there already gets just these sources (OPTNUGET-031).
    ///
    /// # Errors
    ///
    /// Returns what is wrong with them, which also stands below the box from then on.
    pub(crate) fn take_mapping(&mut self) -> Result<(), String> {
        let earlier = self.files.clone();
        let pattern = self.pattern.trim().to_owned();
        let is_known = self.mappings().iter().any(|mapping| mapping.pattern.eq_ignore_ascii_case(&pattern));
        let unmapped = if is_known { self.change(&NugetChange::Unmap { pattern: pattern.clone() }) } else { Ok(()) };
        let map = NugetChange::Map { pattern, sources: self.ticked.iter().cloned().collect() };
        if let Err(message) = unmapped.and_then(|()| self.change(&map)) {
            self.files = earlier;
            self.mapping_message = Some(message.clone());
            return Err(message);
        }
        self.show_mapping(None);
        Ok(())
    }

    /// Takes the selected pattern out of the mapping (OPTNUGET-032).
    ///
    /// # Errors
    ///
    /// Returns why it stays.
    pub(crate) fn remove_mapping(&mut self) -> Result<(), String> {
        let pattern = self.mapping.clone().ok_or("No pattern is selected.")?;
        self.change(&NugetChange::Unmap { pattern })?;
        self.show_mapping(None);
        Ok(())
    }

    /// Takes all patterns out of the mapping, or none when one of them cannot go (OPTNUGET-032).
    ///
    /// # Errors
    ///
    /// Returns why they stay.
    pub(crate) fn remove_mappings(&mut self) -> Result<(), String> {
        let earlier = self.files.clone();
        for mapping in self.mappings() {
            if let Err(message) = self.change(&NugetChange::Unmap { pattern: mapping.pattern }) {
                self.files = earlier;
                return Err(message);
            }
        }
        self.show_mapping(None);
        Ok(())
    }

    /// Takes over what stands in the boxes and was not confirmed, as OK does (OPTNUGET-011). A new source without an address is given up.
    ///
    /// # Errors
    ///
    /// Returns what is wrong in the boxes.
    pub(crate) fn settle(&mut self) -> Result<(), String> {
        self.settle_source()?;
        self.settle_mapping()
    }

    /// Does that for the boxes of a source.
    fn settle_source(&mut self) -> Result<(), String> {
        if self.is_new && self.address.trim().is_empty() {
            self.show_source(None);
        }
        if self.has_typed_source() { self.take_source() } else { Ok(()) }
    }

    /// Does that for the boxes of a mapping.
    fn settle_mapping(&mut self) -> Result<(), String> {
        if self.has_typed_mapping() { self.take_mapping() } else { Ok(()) }
    }

    /// Returns the source that is shown as `name`.
    fn shown_as(&self, name: &str) -> Result<ConfiguredSource, String> {
        self.sources().into_iter().find(|source| told_name(source) == name).ok_or_else(|| "There is no source with this name.".to_owned())
    }

    /// Makes `change` in the files.
    fn change(&mut self, change: &NugetChange) -> Result<(), String> {
        let files = self.files.as_ref().ok_or("The configuration files were not read yet.")?;
        self.files = Some(files.with_change(change).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Returns the change that moves the selected source in `direction`.
    fn move_of_source(&self, direction: MoveDirection) -> Option<NugetChange> {
        self.selected.clone().map(|name| NugetChange::Move { name, direction })
    }

    /// Selects `source` and shows its name and its address in the boxes, or empties them.
    fn show_source(&mut self, source: Option<&ConfiguredSource>) {
        self.selected = source.map(|shown| shown.name().to_owned());
        self.name = source.map(told_name).unwrap_or_default();
        self.address = source.map(ConfiguredSource::shown_address).unwrap_or_default();
        self.is_new = false;
        self.source_message = None;
    }

    /// Selects `mapping` and shows it in the box and the ticks below it, or empties them.
    fn show_mapping(&mut self, mapping: Option<ConfiguredMapping>) {
        self.mapping = mapping.as_ref().map(|shown| shown.pattern.clone());
        let (pattern, sources) = mapping.map(|shown| (shown.pattern, shown.sources)).unwrap_or_default();
        self.pattern = pattern;
        self.ticked = sources.into_iter().collect();
        self.mapping_message = None;
    }
}

#[cfg(test)]
#[path = "../tests/unit/source_draft.rs"]
mod tests;
