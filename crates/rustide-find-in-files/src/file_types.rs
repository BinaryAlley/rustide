//! The [`FileTypes`] type, and the settings that keep it (FINDFILES-007, FINDFILES-070).

use std::borrow::Cow;

use gpui::App;
use rustide_text_search::MAXIMUM_TEXT_LENGTH;
use rustide_user_interface::{EarlierTexts, Setting, SettingsRegistry};

/// The rows that the list of File types always ends with: the default, one for C# and web projects and one for C++ (FINDFILES-019).
const LASTING_ROWS: [&str; 3] = [
    r"!*\bin\*;!*\obj\*;!*\.*\*",
    "*.cs;*.vb;*.resx;*.xsd;*.wsdl;*.htm;*.html;*.aspx;*.ascx;*.asmx;*.svc;*.asax;*.config;*.asp;*.asa;*.cshtml;*.vbhtml;*.razor;*.css;*.xml",
    "*.ixx;*.cppm;*.c;*.cpp;*.cxx;*.cc;*.tli;*.tlh;*.h;*.hh;*.hpp;*.hxx;*.hh;*.inl;*.ipp;*.rc;*.resx;*.idl;*.asm;*.inc",
];

/// The types of the last search, which can be empty, unlike the earlier ones.
const FILE_TYPES: Setting<FileTypes> = Setting {
    name: "find-in-files.file-types",
    default: FileTypes::DEFAULT,
    description: "Which files Find in Files searches: patterns such as *.cs separated by ;, with ! before those that leave files out. An empty text means all files.",
};

/// The types that were typed for the last searches.
const EARLIER_FILE_TYPES: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-file-types",
    default: EarlierTexts::new(),
    description: "The last 20 file types that were searched with in Find in Files, the latest first.",
};

/// What the user writes into File types: the patterns of the files that are searched, as [`FileTypeFilter`](crate::file_type_filter::FileTypeFilter) reads
/// them. The user's last ones are kept for the next search.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct FileTypes(Cow<'static, str>);

impl FileTypes {
    /// All files.
    pub(crate) const ALL_FILES: Self = Self(Cow::Borrowed(""));
    /// What is searched until the user chooses something else: everything but the folders for the output of builds and those whose names begin with a dot.
    pub(crate) const DEFAULT: Self = {
        let [default, ..] = LASTING_ROWS;
        Self(Cow::Borrowed(default))
    };

    /// Creates the types that somebody wrote as `text`.
    pub(crate) fn new(text: &str) -> Self {
        Self(Cow::Owned(text.to_owned()))
    }

    /// Returns them as they were written.
    pub(crate) fn text(&self) -> &str {
        &self.0
    }

    /// Checks that they are not too long.
    ///
    /// # Errors
    ///
    /// Returns that they are, in a sentence.
    pub(crate) fn check(&self) -> Result<(), String> {
        let is_too_long = self.0.chars().nth(MAXIMUM_TEXT_LENGTH).is_some();
        if is_too_long { Err(format!("The file types have more than {MAXIMUM_TEXT_LENGTH} characters.")) } else { Ok(()) }
    }

    /// Registers the settings that keep them.
    ///
    /// # Errors
    ///
    /// Returns the name of a setting that is already registered.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        SettingsRegistry::register(app, &FILE_TYPES)?;
        SettingsRegistry::register(app, &EARLIER_FILE_TYPES)
    }

    /// Returns those that the user chose last.
    pub(crate) fn chosen_last(app: &App) -> Self {
        SettingsRegistry::get(app, &FILE_TYPES)
    }

    /// Returns the texts that the user searched with last, the latest first.
    pub(crate) fn earlier_texts(app: &App) -> EarlierTexts {
        SettingsRegistry::get(app, &EARLIER_FILE_TYPES)
    }

    /// Returns the rows of the list: the earlier texts, and then those that are always there.
    pub(crate) fn rows(app: &App) -> Vec<String> {
        let earlier = Self::earlier_texts(app);
        let typed = earlier.texts().iter().map(String::as_str).filter(|text| !LASTING_ROWS.contains(text));
        typed.chain(LASTING_ROWS).map(str::to_owned).collect()
    }

    /// Keeps them as the user's last choice. They become no earlier ones by it.
    pub(crate) fn keep_choice(&self, app: &mut App) {
        SettingsRegistry::set(app, &FILE_TYPES, self.clone());
    }

    /// Keeps them as those that the user searched with last. A row that the list always has takes no place among the earlier ones.
    pub(crate) fn keep(&self, app: &mut App) {
        self.keep_choice(app);
        if !LASTING_ROWS.contains(&self.text()) {
            let texts = Self::earlier_texts(app).with_latest(self.text());
            SettingsRegistry::set(app, &EARLIER_FILE_TYPES, texts);
        }
    }
}
