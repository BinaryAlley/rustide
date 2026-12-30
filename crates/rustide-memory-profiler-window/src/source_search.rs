//! Finding the declaration of a type or a method in the files of the open solution (MEMPROF-052, MEMPROF-093).

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{App, Entity, Task};
use rustide_editor::{NavigationOutline, NavigationType};
use rustide_editor_view::StructureProviders;
use rustide_text::{Bias, ByteOffset, EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{DocumentWell, FileAccess, SystemEncoding, TextSurfaceHandle};
use rustide_workspace::{SolutionTree, SourcePosition, TextFile};

use crate::type_text::TypeText;

/// The largest file that is looked through: 64 MiB. Nobody writes a type in a larger one.
const LARGEST_FILE: u64 = 64 * 1024 * 1024;

/// The type whose declaration is searched, as far as the runtime tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WantedType {
    /// Its name with its namespace, without type arguments and dimensions.
    path: String,
    /// How many type arguments it has.
    argument_count: usize,
    /// Whether the runtime tells a namespace. It tells a nested type without what is around it, so without a namespace it may be one (MEMPROF-053).
    has_namespace: bool,
}

/// A declaration of the type in the text of a file.
#[derive(Debug)]
pub(crate) struct FoundDeclaration {
    /// The file.
    pub(crate) path: PathBuf,
    /// The text.
    text: TextSnapshot,
    /// The name in it.
    name: Range<ByteOffset>,
    /// Whether that is the text of an open document, which can have been edited since.
    is_of_document: bool,
}

/// One look through the files of the solution. Everything it needs was taken on the user interface thread.
#[derive(Debug)]
pub(crate) struct SourceSearch {
    /// The type.
    wanted: WantedType,
    /// The member of it whose declaration is wanted, if it is not that of the type (MEMPROF-093).
    member: Option<String>,
    /// The files.
    tree: Arc<SolutionTree>,
    /// What finds the types in a text.
    providers: StructureProviders,
    /// The texts of the open documents, which take the place of their files.
    shown: HashMap<PathBuf, TextSnapshot>,
    /// Which files may be used by the one who asked.
    access: FileAccess,
    /// How the encodings of the files are found.
    detection: EncodingDetection,
    /// Whether it is to stop, because nobody waits for it any more.
    is_canceled: Arc<AtomicBool>,
}

/// A look that is under way. Dropping it stops the look.
#[derive(Debug)]
pub(crate) struct RunningSearch {
    /// The way to stop it.
    is_canceled: Arc<AtomicBool>,
    /// The task that waits for it.
    _task: Task<()>,
}

impl Drop for RunningSearch {
    fn drop(&mut self) {
        self.is_canceled.store(true, Ordering::Relaxed);
    }
}

impl RunningSearch {
    /// Creates the look that `task` waits for and that `is_canceled` stops.
    pub(crate) const fn new(is_canceled: Arc<AtomicBool>, task: Task<()>) -> Self {
        Self { is_canceled, _task: task }
    }
}

impl WantedType {
    /// Returns the type `text`, or that of the elements when it is an array.
    pub(crate) fn of(text: &TypeText) -> Self {
        let (path, argument_count) = without_arguments(&text.full_name);
        Self { path, argument_count, has_namespace: !text.namespace.is_empty() }
    }

    /// Returns the name without its namespace.
    fn simple_name(&self) -> &str {
        self.path.rsplit('.').next().unwrap_or(&self.path)
    }

    /// Returns whether the declaration of a type that is called `declared`, with its namespace and the types around it, is that of the type: surely, or
    /// perhaps because it is nested. `None` means that it is another one.
    fn matches(&self, declared: &str) -> Option<bool> {
        let (path, argument_count) = without_arguments(declared);
        if argument_count != self.argument_count {
            return None;
        }
        if path == self.path {
            return Some(true);
        }
        (!self.has_namespace && path.rsplit('.').next() == Some(&self.path)).then_some(false)
    }
}

impl FoundDeclaration {
    /// Returns where the name is now: in the file, or in the document at its path among `documents` after the edits since.
    pub(crate) fn place_now(&self, documents: &Entity<DocumentWell>, app: &App) -> Option<Range<SourcePosition>> {
        let Range { start, end } = self.name;
        if !self.is_of_document {
            return Some(SourcePosition::of(start, &self.text)..SourcePosition::of(end, &self.text));
        }
        let surface: TextSurfaceHandle = documents.read(app).find(&self.path)?.text_surface(app).ok()??;
        let now = |offset, bias| surface.map_offset(offset, self.text.version(), bias, app);
        let (start, end) = now(start, Bias::Right).zip(now(end, Bias::Left)).filter(|(start, end)| start < end)?;
        let text = surface.text_snapshot(app)?;
        Some(SourcePosition::of(start, &text)..SourcePosition::of(end, &text))
    }
}

impl SourceSearch {
    /// Creates the look for `wanted` in the files of `tree` and the texts of `documents`, for the one on whose behalf something happens now.
    pub(crate) fn new(wanted: WantedType, tree: Arc<SolutionTree>, documents: &Entity<DocumentWell>, app: &App) -> Self {
        let entries = documents.read(app).documents();
        let shown = entries.into_iter().filter_map(|entry| Some((entry.path().to_path_buf(), entry.text_snapshot(app)?))).collect();
        Self {
            wanted,
            member: None,
            tree,
            providers: StructureProviders::now(app),
            shown,
            access: FileAccess::now(app),
            detection: SystemEncoding::detection(app),
            is_canceled: Arc::default(),
        }
    }

    /// Returns the look for the member called `member` of the type, or for the type itself without one.
    pub(crate) fn for_member(self, member: Option<String>) -> Self {
        Self { member, ..self }
    }

    /// Returns where `declared` has the names that are wanted: those of all members with the name, or its own when it has none, as for a constructor that the
    /// compiler has added.
    fn names_in(&self, declared: &NavigationType) -> Vec<Range<ByteOffset>> {
        let members = declared.members.iter().filter(|member| self.member.as_ref() == Some(&member.name));
        let names: Vec<Range<ByteOffset>> = members.map(|member| member.name_range.clone()).collect();
        if names.is_empty() { vec![declared.name.clone()] } else { names }
    }

    /// Returns the way to stop it.
    pub(crate) fn canceling(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.is_canceled)
    }

    /// Looks through the files and returns the declarations in the order of their files. Those that are surely of the type come alone, when there are any. It
    /// reads the disk and parses, so it is work for the background.
    pub(crate) fn run(&self) -> Vec<FoundDeclaration> {
        let files: BTreeSet<&Path> = self.tree.files_below(self.tree.root()).filter(|path| self.providers.of(path).is_some()).collect();
        let (mut sure, mut possible) = (Vec::new(), Vec::new());
        for path in files {
            if self.is_canceled.load(Ordering::Relaxed) {
                return Vec::new();
            }
            let Some((text, is_of_document)) = self.text_of(path) else { continue };
            let outline = self.providers.of(path).and_then(|provider| provider.navigation_outline(&text));
            for declared in outline.iter().flat_map(NavigationOutline::types) {
                let Some(is_sure) = self.wanted.matches(&declared.full_name) else { continue };
                let of_name = |name| FoundDeclaration { path: path.to_path_buf(), text: text.clone(), name, is_of_document };
                let found = self.names_in(declared).into_iter().map(of_name);
                if is_sure { sure.extend(found) } else { possible.extend(found) }
            }
        }
        if sure.is_empty() { possible } else { sure }
    }

    /// Returns the text of the file at `path` and whether that is the one of an open document, or `None` when the file cannot be read or may not be used, or
    /// does not have the name in it, so that nothing has to be parsed.
    fn text_of(&self, path: &Path) -> Option<(TextSnapshot, bool)> {
        // The name alone has to allow it first, since asking the disk for a path on another computer would tell that computer about it.
        self.access.check(path, None).ok()?;
        self.access.check_on_disk(path).ok()?;
        if let Some(text) = self.shown.get(path) {
            return Some((text.clone(), true));
        }
        fs::metadata(path).ok().filter(|file| file.is_file() && file.len() <= LARGEST_FILE)?;
        let file = TextFile::read_as(path, self.detection).ok()?;
        file.text.contains(self.wanted.simple_name()).then(|| (TextSnapshot::new(&file.text, TextVersion::default()), false))
    }
}

/// Returns the name `text` of a type without type arguments and dimensions, and how many arguments it has, those of the types around it included.
fn without_arguments(text: &str) -> (String, usize) {
    let (mut name, mut depth, mut count) = (String::new(), 0_usize, 0_usize);
    for character in text.chars() {
        match (character, depth) {
            // What follows are the dimensions of an array.
            ('[', 0) => break,
            ('<', 0) | (',', 1) => count = count.saturating_add(1),
            (_, 0) => name.push(character),
            _ => {}
        }
        match character {
            '<' | '[' | '(' => depth = depth.saturating_add(1),
            '>' | ']' | ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    (name, count)
}

#[cfg(test)]
#[path = "../tests/unit/source_search.rs"]
mod tests;
