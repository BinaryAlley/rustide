//! The [`RememberedTabs`] type.

use std::path::Path;

use serde_json::{Value, json};

use crate::{
    RememberedFloatingPlace, SolutionStateError, SolutionStateFolder, TabWords,
    remembered_document::FLOATING,
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "tabs.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("open-tabs", "tabs");

/// How many tabs are remembered (SOLSTATE-035).
const TAB_LIMIT: usize = 200;

/// The field with the words.
const WORDS: &str = "words";
/// The field that says at which place among all tabs it stands.
const INDEX: &str = "index";
/// The field that says whether the tab is pinned.
const IS_PINNED: &str = "isPinned";
/// The field that says how many of the others were used later.
const RECENCY: &str = "recency";

/// The tabs that were open with a solution and are no files, in tab order, as `tabs.json` in its state folder keeps them beside the documents (SOLSTATE-035).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedTabs {
    /// The tabs.
    pub tabs: Vec<RememberedTab>,
}

/// A tab that was open with a solution and is no file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedTab {
    /// What it shows.
    pub words: TabWords,
    /// Its place among all tabs that are remembered, those of files included, counted from 0.
    pub index: usize,
    /// Whether it is pinned.
    pub is_pinned: bool,
    /// How many of the documents and tabs were used after it: 0 for the active one (SOLSTATE-028).
    pub recency: usize,
    /// Where it floated, or `None` when it was in the document well (SOLSTATE-036).
    pub floating: Option<RememberedFloatingPlace>,
}

impl RememberedTabs {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. Tabs that make no sense are left out.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let listed = read_list(folder, FILE_NAME, KIND)?;
        let mut tabs: Vec<RememberedTab> = listed.iter().filter_map(|value| RememberedTab::from_json(value, folder.solution_folder())).collect();
        // First put in order, because those in front come back, wherever the file has them.
        tabs.sort_by_key(|tab| tab.index);
        tabs.truncate(TAB_LIMIT);
        Some(Self { tabs })
    }

    /// Remembers the tabs in `folder`, in place of what was remembered. Without tabs the file goes, and nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let listed = self.tabs.iter().filter_map(|tab| tab.to_json(folder.solution_folder())).take(TAB_LIMIT).collect();
        write_list(folder, FILE_NAME, KIND, listed)
    }
}

impl RememberedTab {
    /// Returns the tab as it is remembered for the solution in `solution_folder`, or `None` when its words cannot be.
    fn to_json(&self, solution_folder: &Path) -> Option<Value> {
        Some(json!({
            WORDS: self.words.to_json(solution_folder)?,
            INDEX: self.index,
            IS_PINNED: self.is_pinned,
            RECENCY: self.recency,
            FLOATING: self.floating.as_ref().map(RememberedFloatingPlace::to_json),
        }))
    }

    /// Returns the tab that `value` holds for the solution in `solution_folder`, or `None` when its words make no sense. Everything else can be missing.
    fn from_json(value: &Value, solution_folder: &Path) -> Option<Self> {
        let number = |field: &str| value.get(field).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok()).unwrap_or(usize::MAX);
        Some(Self {
            words: TabWords::from_json(value.get(WORDS)?, solution_folder)?,
            index: number(INDEX),
            is_pinned: value.get(IS_PINNED).and_then(Value::as_bool).unwrap_or_default(),
            recency: number(RECENCY),
            floating: value.get(FLOATING).and_then(RememberedFloatingPlace::from_json),
        })
    }
}
