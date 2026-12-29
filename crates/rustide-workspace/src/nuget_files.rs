//! The [`NugetFiles`] type.

use std::{
    fmt,
    path::{Path, PathBuf},
    slice,
};

use rustide_text::EncodingDetection;

use crate::{
    ChildPlace, NugetFilesError, TextFile, TextInsertions, XmlElement, XmlElements, escape_attribute,
    source_address::{has_account_in, is_same_server, is_source_address, shown_address, with_account_of},
    source_element_name::{decoded_element_name, encoded_element_name},
};

/// The section with the sources.
const SOURCES: &str = "packageSources";

/// The section with the names of the sources that are switched off.
const DISABLED: &str = "disabledPackageSources";

/// The section with the accounts for the sources.
const CREDENTIALS: &str = "packageSourceCredentials";

/// The section that says which packages come from which source.
const MAPPING: &str = "packageSourceMapping";

/// The most characters of the name of a source.
const NAME_LENGTH: usize = 256;

/// The most characters of the pattern of a mapping, which is what NuGet takes for the name of a package.
const PATTERN_LENGTH: usize = 100;

/// The NuGet configuration files that count for a folder, the one with the highest priority first, and what they say together about the sources of packages
/// (specs/options/pages/nuget-package-manager.md).
///
/// A change gives new files and leaves these as they are, so whoever has both knows what has to be written, and what has to be in the files still. Only what
/// is changed is written anew; everything else in a file stays byte for byte (OPTNUGET-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NugetFiles {
    /// The files.
    files: Vec<NugetFile>,
}

/// One NuGet configuration file.
#[derive(Clone, PartialEq, Eq)]
pub struct NugetFile {
    /// Where it is.
    pub path: PathBuf,
    /// Whether it is one of those for the whole computer, which are never written.
    pub is_machine_wide: bool,
    /// What it holds, which can be a password.
    pub text: String,
}

/// A source of packages as the files name it.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfiguredSource {
    /// Its name.
    name: String,
    /// Its address or folder as it is written, which can hold an account and a password.
    address: String,
    /// The number of its file.
    file: usize,
    /// Whether it is named in a file for the whole computer, so that it can only be switched on and off.
    is_machine_wide: bool,
    /// Whether it is switched on.
    is_enabled: bool,
}

/// Which sources the packages come from whose names a pattern matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredMapping {
    /// The pattern.
    pub pattern: String,
    /// The names of the sources.
    pub sources: Vec<String>,
}

/// The two directions in which a source can move in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    /// Towards the first one.
    Up,
    /// Towards the last one.
    Down,
}

/// A change to what the files say about sources.
#[derive(Clone, PartialEq, Eq)]
pub enum NugetChange {
    /// Adds a source behind the others (OPTNUGET-014).
    Add {
        /// Its name.
        name: String,
        /// Its address or folder.
        address: String,
    },
    /// Gives a source another name or address (OPTNUGET-015).
    Change {
        /// Its name so far.
        name: String,
        /// Its name from then on, which can be the same.
        new_name: String,
        /// Its address from then on, or `None` when it keeps the one that it has.
        address: Option<String>,
    },
    /// Takes a source out (OPTNUGET-016).
    Remove {
        /// Its name.
        name: String,
    },
    /// Switches a source on or off (OPTNUGET-017).
    Switch {
        /// Its name.
        name: String,
        /// Whether it is on from then on.
        is_enabled: bool,
    },
    /// Moves a source by one place (OPTNUGET-018).
    Move {
        /// Its name.
        name: String,
        /// Where to.
        direction: MoveDirection,
    },
    /// Says that packages with a name that a pattern matches come from some sources, in addition to those that are said already (OPTNUGET-031).
    Map {
        /// The pattern.
        pattern: String,
        /// The names of the sources.
        sources: Vec<String>,
    },
    /// Takes a pattern out of the mapping of all sources (OPTNUGET-032).
    Unmap {
        /// The pattern.
        pattern: String,
    },
}

/// An element of a section that has a key, after all files were read together.
struct KeyedElement {
    /// The number of its file.
    file: usize,
    /// Its key.
    key: String,
    /// The value of its attribute `value`, if it has one.
    value: Option<String>,
    /// The patterns in it, for one of the mapping.
    patterns: Vec<String>,
}

impl fmt::Debug for NugetFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("NugetFile").field("is_machine_wide", &self.is_machine_wide).finish_non_exhaustive()
    }
}

impl fmt::Debug for ConfiguredSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ConfiguredSource").field("is_machine_wide", &self.is_machine_wide).field("is_enabled", &self.is_enabled).finish_non_exhaustive()
    }
}

impl fmt::Debug for NugetChange {
    /// Tells only what kind of change it is, because an address can hold a password.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Add { .. } => "Add",
            Self::Change { .. } => "Change",
            Self::Remove { .. } => "Remove",
            Self::Switch { .. } => "Switch",
            Self::Move { .. } => "Move",
            Self::Map { .. } => "Map",
            Self::Unmap { .. } => "Unmap",
        })
    }
}

impl ConfiguredSource {
    /// Returns its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns whether it is named in a file for the whole computer, so that it can only be switched on and off.
    pub const fn is_machine_wide(&self) -> bool {
        self.is_machine_wide
    }

    /// Returns whether it is switched on.
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Returns its address or folder without an account and a password (OPTNUGET-020).
    pub fn shown_address(&self) -> String {
        shown_address(&self.address)
    }
}

impl NugetFiles {
    /// Reads the files at `places`, the one with the highest priority first, each with whether it is one for the whole computer. This blocks, so it belongs
    /// on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`NugetFilesError::Unreadable`] when one cannot be read, and what [`Self::new`] returns.
    pub fn read(places: Vec<(PathBuf, bool)>, detection: EncodingDetection) -> Result<Self, NugetFilesError> {
        let read = places.into_iter().map(|(path, is_machine_wide)| {
            let file = TextFile::read_as(&path, detection).map_err(|error| NugetFilesError::Unreadable { file: name_of(&path), reason: error.reason() })?;
            Ok(NugetFile { path, is_machine_wide, text: file.text })
        });
        Self::new(read.collect::<Result<_, NugetFilesError>>()?)
    }

    /// Creates the value for `files`, the one with the highest priority first.
    ///
    /// # Errors
    ///
    /// Returns [`NugetFilesError::Broken`] when one of them is no valid configuration file, so that nobody writes into it.
    pub fn new(files: Vec<NugetFile>) -> Result<Self, NugetFilesError> {
        files.iter().try_for_each(check)?;
        Ok(Self { files })
    }

    /// Returns the files, the one with the highest priority first.
    pub fn files(&self) -> &[NugetFile] {
        &self.files
    }

    /// Returns the sources in the order in which NuGet asks them: those of the file with the lowest priority first.
    pub fn sources(&self) -> Vec<ConfiguredSource> {
        let disabled = self.keyed(DISABLED);
        let sources = self.keyed(SOURCES).into_iter().filter_map(|element| {
            Some(ConfiguredSource {
                address: element.value?,
                file: element.file,
                is_machine_wide: self.is_machine_wide(element.file),
                is_enabled: !disabled.iter().any(|off| is_same_name(&off.key, &element.key)),
                name: element.key,
            })
        });
        sources.collect()
    }

    /// Returns the patterns of the mapping with their sources, in the order in which the files name them.
    pub fn mappings(&self) -> Vec<ConfiguredMapping> {
        let mut mappings: Vec<ConfiguredMapping> = Vec::new();
        for element in self.keyed(MAPPING) {
            for pattern in element.patterns {
                match mappings.iter_mut().find(|mapping| is_same_name(&mapping.pattern, &pattern)) {
                    Some(mapping) => mapping.sources.push(element.key.clone()),
                    None => mappings.push(ConfiguredMapping { pattern, sources: vec![element.key.clone()] }),
                }
            }
        }
        mappings
    }

    /// Returns the files after `change`, of which nothing is written yet.
    ///
    /// # Errors
    ///
    /// Returns why the change cannot be made.
    pub fn with_change(&self, change: &NugetChange) -> Result<Self, NugetFilesError> {
        let changed = match change {
            NugetChange::Add { name, address } => self.with_source(name.trim(), address.trim()),
            NugetChange::Change { name, new_name, address } => self.with_changed_source(name, new_name.trim(), address.as_deref().map(str::trim)),
            NugetChange::Remove { name } => self.without_source(name),
            NugetChange::Switch { name, is_enabled } => self.with_switched_source(name, *is_enabled),
            NugetChange::Move { name, direction } => self.with_moved_source(name, *direction),
            NugetChange::Map { pattern, sources } => self.with_mapping(pattern.trim(), sources),
            NugetChange::Unmap { pattern } => self.without_mapping(pattern),
        }?;
        changed.files.iter().try_for_each(check)?;
        Ok(changed)
    }

    /// Returns each file of `self` that holds something else than in `before`, with its text there.
    pub fn changes_since<'files>(&'files self, before: &'files Self) -> impl Iterator<Item = (&'files NugetFile, &'files str)> {
        let earlier = |file: &NugetFile| before.files.iter().find(|other| other.path == file.path);
        self.files.iter().filter_map(move |file| earlier(file).filter(|other| other.text != file.text).map(|other| (file, other.text.as_str())))
    }

    /// Returns the files with the source `name` at `address` behind the others.
    fn with_source(&self, name: &str, address: &str) -> Result<Self, NugetFilesError> {
        self.check_new_name(name)?;
        if !is_source_address(address) {
            return Err(NugetFilesError::NoAddress);
        }
        let line = format!(r#"<add key="{}" value="{}" />"#, escape_attribute(name), escape_attribute(address));
        let added = self.with_lines_in(SOURCES, &[line])?;
        // An entry that was left over from an earlier source of this name would switch the new one off.
        if added.keyed(DISABLED).iter().any(|off| is_same_name(&off.key, name)) { added.with_switched_source(name, true) } else { Ok(added) }
    }

    /// Returns the files with the name `new_name` and, if one is given, the address `address` for the source `name`. What the files say about it elsewhere goes
    /// with its name: whether it is on, its account and its mapping.
    fn with_changed_source(&self, name: &str, new_name: &str, address: Option<&str>) -> Result<Self, NugetFilesError> {
        let source = self.changeable(name)?;
        if !is_same_name(name, new_name) {
            self.check_new_name(new_name)?;
        }
        let address = address.filter(|address| *address != source.shown_address());
        if let Some(address) = address {
            if !is_source_address(address) {
                return Err(NugetFilesError::NoAddress);
            }
            if !is_same_server(&source.address, address) {
                self.check_no_account(name)?;
                if has_account_in(&source.address) {
                    return Err(NugetFilesError::AccountKept { file: self.name_of_file(source.file) });
                }
            }
        }
        let changed = self.edited(|number, xml, edits| {
            for (index, _) in keyed_children(xml, SOURCES, name) {
                xml.set_attribute(edits, index, "key", new_name);
                if let Some(address) = address.filter(|_| number == source.file) {
                    xml.set_attribute(edits, index, "value", &with_account_of(&source.address, address));
                }
            }
            for (index, _) in keyed_children(xml, DISABLED, name).chain(keyed_children(xml, MAPPING, name)) {
                xml.set_attribute(edits, index, "key", new_name);
            }
            for (_, element) in accounts(xml, name) {
                rename_element(element, &encoded_element_name(new_name), edits);
            }
        });
        Ok(changed)
    }

    /// Returns the files without the source `name`. An account that is kept for it stays (OPTNUGET-020).
    fn without_source(&self, name: &str) -> Result<Self, NugetFilesError> {
        self.changeable(name)?;
        Ok(self.edited(|_, xml, edits| {
            for (index, _) in keyed_children(xml, SOURCES, name).chain(keyed_children(xml, DISABLED, name)) {
                xml.remove(edits, index);
            }
        }))
    }

    /// Returns the files with the source `name` switched on, or off unless it `is_enabled`.
    fn with_switched_source(&self, name: &str, is_enabled: bool) -> Result<Self, NugetFilesError> {
        let source = self.source(name)?;
        if source.is_enabled == is_enabled {
            return Ok(self.clone());
        }
        if !is_enabled {
            return self.with_lines_in(DISABLED, &[format!(r#"<add key="{}" value="true" />"#, escape_attribute(&source.name))]);
        }
        let switched = self.edited(|_, xml, edits| {
            for (index, _) in keyed_children(xml, DISABLED, name) {
                xml.remove(edits, index);
            }
        });
        match switched.keyed(DISABLED).iter().find(|off| is_same_name(&off.key, name)) {
            Some(off) => Err(NugetFilesError::OnlyReadable { file: self.name_of_file(off.file) }),
            None => Ok(switched),
        }
    }

    /// Returns the files with the source `name` one place further in `direction`: it changes places with its neighbor.
    fn with_moved_source(&self, name: &str, direction: MoveDirection) -> Result<Self, NugetFilesError> {
        let source = self.changeable(name)?;
        let own: Vec<ConfiguredSource> = self.sources().into_iter().filter(|other| !other.is_machine_wide).collect();
        let neighbor_place = own.iter().position(|other| other.name == source.name).and_then(|place| match direction {
            MoveDirection::Up => place.checked_sub(1),
            MoveDirection::Down => place.checked_add(1),
        });
        let neighbor = neighbor_place.and_then(|place| own.get(place)).ok_or(NugetFilesError::NoPlace)?;
        if neighbor.file != source.file {
            return Err(NugetFilesError::OtherFile);
        }
        Ok(self.edited(|number, xml, edits| {
            let last_of = |wanted: &str| keyed_children(xml, SOURCES, wanted).last().map(|(_, element)| element.place());
            if number == source.file
                && let (Some(own_place), Some(other_place)) = (last_of(&source.name), last_of(&neighbor.name))
            {
                let (own_text, other_text) = (xml.source(own_place.clone()).to_owned(), xml.source(other_place.clone()).to_owned());
                edits.replace(own_place, other_text);
                edits.replace(other_place, own_text);
            }
        }))
    }

    /// Returns the files in which packages that `pattern` matches come from `sources` too.
    fn with_mapping(&self, pattern: &str, sources: &[String]) -> Result<Self, NugetFilesError> {
        if !is_pattern(pattern) {
            return Err(NugetFilesError::NoPattern);
        }
        if sources.is_empty() {
            return Err(NugetFilesError::NoSourceChosen);
        }
        let package = format!(r#"<package pattern="{}" />"#, escape_attribute(pattern));
        let mut changed = self.clone();
        for name in sources {
            let source = self.source(name)?;
            let mapped = changed.keyed(MAPPING).into_iter().find(|element| is_same_name(&element.key, &source.name));
            changed = match mapped {
                Some(element) if element.patterns.iter().any(|other| is_same_name(other, pattern)) => changed,
                Some(element) if changed.is_machine_wide(element.file) => {
                    return Err(NugetFilesError::OnlyReadable { file: changed.name_of_file(element.file) });
                }
                Some(element) => changed.edited(|number, xml, edits| {
                    if number == element.file
                        && let Some((index, _)) = keyed_children(xml, MAPPING, &element.key).last()
                    {
                        xml.insert_child(edits, index, ChildPlace::Last, slice::from_ref(&package));
                    }
                }),
                None => {
                    let opened = format!(r#"<packageSource key="{}">"#, escape_attribute(&source.name));
                    changed.with_lines_in(MAPPING, &[opened, format!("  {package}"), "</packageSource>".to_owned()])?
                }
            };
        }
        Ok(changed)
    }

    /// Returns the files without `pattern` in the mapping. A source without any pattern goes out of the mapping, because NuGet takes no such one.
    fn without_mapping(&self, pattern: &str) -> Result<Self, NugetFilesError> {
        let has_pattern = |files: &Self| files.keyed(MAPPING).into_iter().find(|element| element.patterns.iter().any(|other| is_same_name(other, pattern)));
        if has_pattern(self).is_none() {
            return Err(NugetFilesError::UnknownPattern);
        }
        let changed = self.edited(|_, xml, edits| {
            for (index, _) in section_children(xml, MAPPING) {
                let packages: Vec<(usize, bool)> =
                    xml.children(index).filter_map(|(child, _)| Some((child, is_same_name(&xml.attribute(child, "pattern")?, pattern)))).collect();
                if packages.iter().any(|(_, is_meant)| *is_meant) && packages.iter().all(|(_, is_meant)| *is_meant) {
                    xml.remove(edits, index);
                } else {
                    packages.iter().filter(|(_, is_meant)| *is_meant).for_each(|(child, _)| xml.remove(edits, *child));
                }
            }
        });
        match has_pattern(&changed) {
            Some(element) => Err(NugetFilesError::OnlyReadable { file: self.name_of_file(element.file) }),
            None => Ok(changed),
        }
    }

    /// Returns the elements of the section `section` that have a key, as all files say it together: a file with a higher priority replaces what those below it
    /// say about a key, and `clear` takes out everything that they say.
    fn keyed(&self, section: &str) -> Vec<KeyedElement> {
        let mut read: Vec<KeyedElement> = Vec::new();
        for (file, NugetFile { text, .. }) in self.files.iter().enumerate().rev() {
            let xml = XmlElements::of(text);
            for (index, element) in section_children(&xml, section) {
                if element.name == "clear" {
                    read.clear();
                    continue;
                }
                let Some(key) = xml.attribute(index, "key") else { continue };
                let patterns = xml.children(index).filter_map(|(child, _)| xml.attribute(child, "pattern")).collect();
                let keyed = KeyedElement { file, value: xml.attribute(index, "value"), patterns, key };
                match read.iter_mut().find(|other| is_same_name(&other.key, &keyed.key)) {
                    Some(other) => *other = keyed,
                    None => read.push(keyed),
                }
            }
        }
        read
    }

    /// Returns the source `name`.
    fn source(&self, name: &str) -> Result<ConfiguredSource, NugetFilesError> {
        self.sources().into_iter().find(|source| is_same_name(&source.name, name)).ok_or(NugetFilesError::UnknownSource)
    }

    /// Returns the source `name`, which is none of the whole computer.
    fn changeable(&self, name: &str) -> Result<ConfiguredSource, NugetFilesError> {
        self.source(name).and_then(|source| if source.is_machine_wide { Err(NugetFilesError::MachineWide) } else { Ok(source) })
    }

    /// Checks that a source can get the name `name`.
    fn check_new_name(&self, name: &str) -> Result<(), NugetFilesError> {
        if name.is_empty() || name.chars().count() > NAME_LENGTH || name.chars().any(char::is_control) {
            return Err(NugetFilesError::NoName);
        }
        if self.source(name).is_ok() {
            return Err(NugetFilesError::KnownName);
        }
        self.check_no_account(name)
    }

    /// Checks that the files hold no account for a source `name`, which another server would get then (OPTNUGET-020).
    fn check_no_account(&self, name: &str) -> Result<(), NugetFilesError> {
        let holds = |file: &&NugetFile| accounts(&XmlElements::of(&file.text), name).next().is_some();
        self.files.iter().find(holds).map_or(Ok(()), |file| Err(NugetFilesError::AccountKept { file: name_of(&file.path) }))
    }

    /// Returns whether the file `number` is one for the whole computer.
    fn is_machine_wide(&self, number: usize) -> bool {
        self.files.get(number).is_none_or(|file| file.is_machine_wide)
    }

    /// Returns the name of the file `number`, for a message.
    fn name_of_file(&self, number: usize) -> String {
        self.files.get(number).map_or_default(|file| name_of(&file.path))
    }

    /// Returns the files with `lines` at the end of the section `section` of the file in which NuGet itself would put them (OPTNUGET-013): the closest one that
    /// clears what those below it say, or else the one of the user, which has the lowest priority of those that can be written.
    fn with_lines_in(&self, section: &str, lines: &[String]) -> Result<Self, NugetFilesError> {
        let own = || self.files.iter().enumerate().filter(|(_, file)| !file.is_machine_wide);
        let clears = |file: &NugetFile| section_children(&XmlElements::of(&file.text), section).any(|(_, element)| element.name == "clear");
        let chosen = own().find(|(_, file)| clears(file)).or_else(|| own().next_back()).ok_or(NugetFilesError::NoFile)?.0;
        Ok(self.edited(|number, xml, edits| {
            if number != chosen {
                return;
            }
            if let Some((index, _)) = sections(xml, section).last() {
                xml.insert_child(edits, index, ChildPlace::Last, lines);
            } else if let Some(root) = root_of(xml) {
                let step = xml.step();
                let inside = lines.iter().map(|line| format!("{step}{line}"));
                let block: Vec<String> = [format!("<{section}>")].into_iter().chain(inside).chain([format!("</{section}>")]).collect();
                xml.insert_child(edits, root, ChildPlace::Last, &block);
            }
        }))
    }

    /// Returns the files after `edit` was asked about each that can be written, by its number.
    fn edited(&self, edit: impl Fn(usize, &XmlElements<'_>, &mut TextInsertions<'_>)) -> Self {
        let files = self.files.iter().enumerate().map(|(number, file)| {
            if file.is_machine_wide {
                return file.clone();
            }
            let mut edits = TextInsertions::new(&file.text);
            edit(number, &XmlElements::of(&file.text), &mut edits);
            NugetFile { text: edits.finish(), ..file.clone() }
        });
        Self { files: files.collect() }
    }
}

/// Checks that `file` is valid XML with the root element of a configuration file.
fn check(file: &NugetFile) -> Result<(), NugetFilesError> {
    let xml = XmlElements::of(&file.text);
    // The reason of the reader can quote the file, which can hold a password, so only its name is told.
    let is_valid = xml.check().is_ok() && root_of(&xml).is_some();
    if is_valid { Ok(()) } else { Err(NugetFilesError::Broken { file: name_of(&file.path) }) }
}

/// Returns the index of the root element of a configuration file.
fn root_of(xml: &XmlElements<'_>) -> Option<usize> {
    xml.all().find(|(_, element)| element.parent.is_none()).filter(|(_, element)| element.name == "configuration").map(|(index, _)| index)
}

/// Returns the sections `name` of a file, which can have several.
fn sections<'xml>(xml: &'xml XmlElements<'_>, name: &'xml str) -> impl Iterator<Item = (usize, &'xml XmlElement)> {
    root_of(xml).into_iter().flat_map(|root| xml.children(root)).filter(move |(_, element)| element.name == name)
}

/// Returns what is directly in the sections `name` of a file.
fn section_children<'xml>(xml: &'xml XmlElements<'_>, name: &'xml str) -> impl Iterator<Item = (usize, &'xml XmlElement)> {
    sections(xml, name).flat_map(|(index, _)| xml.children(index))
}

/// Returns the elements with the key `key` in the sections `section` of a file.
fn keyed_children<'xml>(xml: &'xml XmlElements<'_>, section: &'xml str, key: &'xml str) -> impl Iterator<Item = (usize, &'xml XmlElement)> {
    section_children(xml, section).filter(move |(index, _)| xml.attribute(*index, "key").is_some_and(|other| is_same_name(&other, key)))
}

/// Returns the elements with an account for the source `name`, which are called after it.
fn accounts<'xml>(xml: &'xml XmlElements<'_>, name: &'xml str) -> impl Iterator<Item = (usize, &'xml XmlElement)> {
    section_children(xml, CREDENTIALS).filter(move |(_, element)| is_same_name(&decoded_element_name(&element.name), name))
}

/// Gives `element` the name `name`, in both of its tags.
fn rename_element(element: &XmlElement, name: &str, edits: &mut TextInsertions<'_>) {
    let starts = [Some(element.tag.start.saturating_add(1)), element.end_tag.as_ref().map(|tag| tag.start.saturating_add(2))];
    for start in starts.into_iter().flatten() {
        edits.replace(start..start.saturating_add(element.name.len()), name.to_owned());
    }
}

/// Returns whether two names of sources, or two patterns, mean the same one, which the case of their letters does not decide.
fn is_same_name(first: &str, second: &str) -> bool {
    first == second || first.to_lowercase() == second.to_lowercase()
}

/// Returns whether `pattern` is one that NuGet takes: the name of a package, or the beginning of one with a star at its end, or the star alone.
fn is_pattern(pattern: &str) -> bool {
    let beginning = pattern.strip_suffix('*');
    let name = beginning.unwrap_or(pattern);
    let is_name = name.chars().all(|character| character.is_alphanumeric() || matches!(character, '.' | '-' | '_'));
    is_name && !pattern.is_empty() && pattern.chars().count() <= PATTERN_LENGTH
}

/// Returns the name of the file at `path`, which is all that a message says of it, because the folders can tell who uses the computer.
fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/nuget_files.rs"]
mod tests;
