//! The [`SearchChoices`] type, and the settings that keep it (FINDFILES-007).

use gpui::App;
use rustide_commands::Guarded;
use rustide_text_search::TextQuery;
use rustide_user_interface::{NewText, Setting, SettingsRegistry, SharedSearch};

use crate::{chosen_folders::ChosenFolders, chosen_part::ChosenPart, file_types::FileTypes, look_in::LookIn};

/// Where the next search looks.
const LOOK_IN: Setting<LookIn> = Setting {
    name: "find-in-files.look-in",
    default: LookIn::EntireSolution,
    description: "Where Find in Files looks: entire-solution, current-project, current-directory, all-open-documents, current-document, or the whole paths of folders separated by ;.",
};

/// Whether the next search of the whole solution looks into open documents that belong to no project (FINDFILES-014).
const INCLUDE_MISCELLANEOUS_FILES: Setting<bool> = Setting {
    name: "find-in-files.include-miscellaneous-files",
    default: true,
    description: "Whether Find in Files also searches open documents that belong to no project when it looks in the entire solution.",
};

/// Whether the next search of folders also looks into those below them (FINDFILES-010).
const INCLUDE_SUBFOLDERS: Setting<bool> = Setting {
    name: "find-in-files.include-subfolders",
    default: true,
    description: "Whether Find in Files also searches the folders below the current directory, or below the folders that were chosen.",
};

/// What a search is told: what to look for and where. Those of the user's last search are kept for the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchChoices {
    /// What to look for, with what an agent needs to read it.
    pub(crate) query: Guarded<TextQuery>,
    /// Where to look.
    pub(crate) look_in: LookIn,
    /// Which part of the current document is searched.
    pub(crate) document_part: ChosenPart,
    /// Which files are searched there.
    pub(crate) file_types: FileTypes,
    /// Whether open documents that belong to no project are searched with the whole solution.
    pub(crate) should_include_miscellaneous_files: bool,
    /// Whether the folders below the searched ones are searched too.
    pub(crate) should_include_subfolders: bool,
}

impl SearchChoices {
    /// Registers the settings that keep the choices.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that is already registered.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        SharedSearch::register(app)?;
        NewText::register(app)?;
        FileTypes::register_settings(app)?;
        ChosenFolders::register_settings(app)?;
        SettingsRegistry::register(app, &LOOK_IN)?;
        SettingsRegistry::register(app, &INCLUDE_MISCELLANEOUS_FILES)?;
        SettingsRegistry::register(app, &INCLUDE_SUBFOLDERS)
    }

    /// Returns what the user chose last. The text is empty when nothing was searched for yet.
    pub(crate) fn chosen_last(app: &App) -> Self {
        Self {
            query: SharedSearch::last_query(app),
            look_in: Self::look_in_chosen_last(app),
            document_part: ChosenPart::chosen_last(app),
            file_types: FileTypes::chosen_last(app),
            should_include_miscellaneous_files: SettingsRegistry::get(app, &INCLUDE_MISCELLANEOUS_FILES),
            should_include_subfolders: SettingsRegistry::get(app, &INCLUDE_SUBFOLDERS),
        }
    }

    /// Returns the text to look for, as guarded as it is.
    pub(crate) fn text(&self) -> Guarded<String> {
        self.query.with_value(self.query.unguarded().text.clone())
    }

    /// Looks for `text` instead, with the options as they are.
    pub(crate) fn set_text(&mut self, text: Guarded<String>) {
        self.query = text.map(|wanted| TextQuery { text: wanted, ..self.query.unguarded().clone() });
    }

    /// Returns where the user chose last to look.
    pub(crate) fn look_in_chosen_last(app: &App) -> LookIn {
        SettingsRegistry::get(app, &LOOK_IN)
    }

    /// Returns the choices with what is searched of a place until the user chooses something else: the default file types, open documents of no project, and
    /// the entire document.
    pub(crate) fn with_first_files(self) -> Self {
        Self {
            document_part: ChosenPart::EntireDocument,
            file_types: FileTypes::DEFAULT,
            should_include_miscellaneous_files: INCLUDE_MISCELLANEOUS_FILES.default,
            should_include_subfolders: INCLUDE_SUBFOLDERS.default,
            ..self
        }
    }

    /// Keeps `look_in` as the user's last choice.
    pub(crate) fn keep_look_in(app: &mut App, look_in: LookIn) {
        SettingsRegistry::set(app, &LOOK_IN, look_in);
    }

    /// Keeps `is_on` for Include miscellaneous files as the user's last choice.
    pub(crate) fn keep_include_miscellaneous_files(app: &mut App, is_on: bool) {
        SettingsRegistry::set(app, &INCLUDE_MISCELLANEOUS_FILES, is_on);
    }

    /// Keeps `is_on` for Include subfolders as the user's last choice.
    pub(crate) fn keep_include_subfolders(app: &mut App, is_on: bool) {
        SettingsRegistry::set(app, &INCLUDE_SUBFOLDERS, is_on);
    }

    /// Keeps where to look and the options as the user's last choices. The text, the folders and the file types stay out of the earlier ones.
    pub(crate) fn keep_all_but_text(&self, app: &mut App) {
        Self::keep_look_in(app, self.look_in.clone());
        self.document_part.keep(app);
        Self::keep_include_miscellaneous_files(app, self.should_include_miscellaneous_files);
        Self::keep_include_subfolders(app, self.should_include_subfolders);
        self.file_types.keep_choice(app);
        SharedSearch::keep_options(app, self.query.unguarded());
    }

    /// Keeps the choices as the user's last ones.
    pub(crate) fn keep(&self, app: &mut App) {
        SharedSearch::keep_text(app, self.text());
        self.file_types.keep(app);
        if let LookIn::Folders(folders) = &self.look_in {
            folders.keep(app);
        }
        self.keep_all_but_text(app);
    }
}
