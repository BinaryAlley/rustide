//! What features hand over to the options window: the extension point for its sections, groups and pages (specs/options/options-window.md).

use std::collections::BTreeMap;

use gpui::{App, Global};

use crate::{CommandDispatcher, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, RegistrationError, SettingsRegistry};

/// Every entry and page of the options window that is registered.
#[derive(Debug, Default)]
pub(crate) struct OptionsRegistry {
    /// The entries, by identifier.
    entries: BTreeMap<&'static str, RegisteredEntry>,
}

impl Global for OptionsRegistry {}

/// What is registered under one identifier.
#[derive(Debug, Default)]
struct RegisteredEntry {
    /// The entry as it was announced, if it was.
    announced: Option<OptionsEntry>,
    /// The page, if a feature has registered one.
    page: Option<OptionsPage>,
}

impl RegisteredEntry {
    /// Returns the entry as the tree shows it.
    fn entry(&self) -> Option<&OptionsEntry> {
        self.announced.as_ref().or_else(|| self.page.as_ref().map(|page| &page.entry))
    }
}

impl OptionsRegistry {
    /// Returns every entry, whether its parent is there or not, sorted by identifier.
    pub(crate) fn entries(app: &App) -> impl Iterator<Item = &OptionsEntry> {
        app.try_global::<Self>().into_iter().flat_map(|registry| registry.entries.values()).filter_map(RegisteredEntry::entry)
    }

    /// Returns the contents of the page `id`, if a feature has registered one.
    pub(crate) fn contents(app: &App, id: &str) -> Option<Vec<OptionsItem>> {
        let registered = app.try_global::<Self>()?.entries.get(id)?;
        registered.page.as_ref().map(|page| OptionsItem::resolved(&page.contents, app))
    }

    /// Returns each setting that is on a page, by its name, with the identifier of the page. When several pages show it, the first one, by identifier, says
    /// where it is and what it is called. Whether agents may change it does not go by the pages' identifiers: they may only when everything that shows it
    /// calls it harmless (OPTIONS-083).
    pub(crate) fn settings(app: &App) -> BTreeMap<&'static str, (&'static str, OptionsSetting)> {
        let mut settings: BTreeMap<&'static str, (&'static str, OptionsSetting)> = BTreeMap::new();
        let pages = app.try_global::<Self>().into_iter().flat_map(|registry| registry.entries.values()).filter_map(|registered| registered.page.as_ref());
        for page in pages {
            for setting in OptionsItem::settings(&OptionsItem::resolved(&page.contents, app)) {
                if let Some(name) = setting.setting() {
                    let (_, first) = settings.entry(name).or_insert((page.entry.id, setting));
                    *first = first.as_protected_as(&setting);
                }
            }
        }
        settings
    }
}

/// Returns whether the page `id` of the options window has something on it that works, so that a button of a window can lead there (OPTIONS-031). A button for
/// another page is drawn in the not-implemented red.
pub fn is_options_page_implemented(app: &App, id: &str) -> bool {
    OptionsRegistry::contents(app, id).is_some_and(|items| {
        OptionsItem::are_texts(&items) || OptionsItem::contains_working(&items, &|command| CommandDispatcher::is_implemented(app, command))
    })
}

/// Announces `entry` in the tree of the options window, with its name and place only (OPTIONS-071). It is drawn in the not-implemented red until a page that
/// works is registered for it or for something inside it. An entry that is announced again keeps its first name and place.
///
/// [`register_options_page`] documents the extension point.
///
/// # Errors
///
/// Never fails today. A feature passes the error on like those of its other registrations.
#[expect(clippy::unnecessary_wraps, reason = "every function that registers something returns a result, so that a later check breaks no feature")]
pub fn register_options_entry(app: &mut App, entry: OptionsEntry) -> Result<(), RegistrationError> {
    let registered = app.default_global::<OptionsRegistry>().entries.entry(entry.id).or_default();
    if registered.announced.is_none() {
        registered.announced = Some(entry);
    }
    Ok(())
}

/// Adds `page` to the options window.
///
/// This is the options window's extension point. Its contract:
///
/// # What a feature gives
///
/// - Its settings, which it registers first ([`SettingsRegistry::register`]).
/// - One page for each place in the tree where settings of it belong: the entry, and what is on the page, from top to bottom ([`OptionsItem`]). Neither the
///   window nor any other feature knows the page; without the feature it is not there.
/// - For a section or group that nobody has announced, its entry ([`register_options_entry`]). Entries and pages arrive in any order: one whose parent is
///   missing is shown as soon as the parent is there.
///
/// # What a feature may rely on
///
/// - The window draws the page, with the theme's colors, the keyboard and everything else. It shows the value in force, keeps what the user chooses until OK,
///   and gives all choices to the settings at once. The feature follows its settings as always, with `observe_global::<SettingsRegistry>`, and needs to know
///   nothing about the window.
/// - An entry that was announced keeps its name and place when a page fills it in, whichever comes first.
/// - A setting is shown by the control that fits its values: a check box for one that is on or off, a box for a whole number, whose limits are those of the
///   setting's type, and a list for one with a few values, each with the name that the feature gives it ([`OptionsSetting`]). What is typed into a box and is
///   no number of the setting never reaches the setting: the window keeps it and does not close with OK (OPTIONS-054).
/// - What works follows from what is there: a check box of a registered setting, a button or link whose command is implemented, or a page of texts only. A page
///   on which nothing works is drawn in the not-implemented red and shows none of its contents, and so is every entry that holds only such pages (OPTIONS-031,
///   OPTIONS-032). The feature marks nothing itself.
/// - Agents read the page as the state `options.window` and each setting as `options.settings`, and cannot use the window (OPTIONS-080).
/// - A setting that another page shows too stays the user's unless both pages say that agents may change it, whatever the pages are called (OPTIONS-083).
///
/// # What a feature must do
///
/// - Say of a setting that agents may change it ([`OptionsSetting::harmless_for_agents`]) only when it protects nobody from anything.
/// - Choose labels that are not used twice on the page.
/// - Give what depends on something else, such as what other features have registered, as [`OptionsItem::Following`], which is asked each time.
///
/// # Errors
///
/// Returns [`RegistrationError::UnknownSetting`] when the page names a setting that is not registered, [`RegistrationError::UnfitControl`] when it shows one
/// with a control that does not fit its values, [`RegistrationError::ProtectedSetting`] when it shows one that decides what AI agents may do, which only
/// Rustide's own section MCP does, and [`RegistrationError::DuplicateOptionsPage`] when the entry has a page already. Nothing of the page is kept then.
///
/// # Examples
///
/// ```
/// use gpui::App;
/// use rustide_user_interface::{
///     GroupPlace, OptionsEntry, OptionsItem, OptionsPage, OptionsSetting, RegistrationError,
///     Setting, SettingsRegistry, register_options_entry, register_options_page,
/// };
///
/// /// Whether the greeting is loud.
/// const IS_LOUD: Setting<bool> = Setting {
///     name: "greeting.is-loud",
///     default: false,
///     description: "Whether the greeting is written in capitals.",
/// };
///
/// /// Registers the options of the greeting feature.
/// fn register_greeting_options(app: &mut App) -> Result<(), RegistrationError> {
///     SettingsRegistry::register(app, &IS_LOUD)
///         .map_err(|name| RegistrationError::DuplicateSetting { name })?;
///     let section = OptionsEntry {
///         id: "greeting",
///         name: "Greeting",
///         parent: None,
///         place: None,
///         search_words: &["hello"],
///     };
///     register_options_entry(app, section)?;
///     let entry = OptionsEntry {
///         id: "greeting.general",
///         name: "General",
///         parent: Some("greeting"),
///         place: Some(GroupPlace::new(100)),
///         search_words: &[],
///     };
///     let loud = OptionsSetting::check_box(&IS_LOUD, "Greet loudly").harmless_for_agents();
///     register_options_page(
///         app,
///         OptionsPage { entry, contents: vec![OptionsItem::Setting(loud)] },
///     )
/// }
///
/// let context = gpui::TestAppContext::single();
/// assert_eq!(context.update(register_greeting_options), Ok(()));
/// ```
pub fn register_options_page(app: &mut App, page: OptionsPage) -> Result<(), RegistrationError> {
    if let Some(name) = OptionsItem::settings(&page.contents).iter().find(|setting| !setting.is_allowed()).and_then(OptionsSetting::setting) {
        return Err(RegistrationError::ProtectedSetting { name });
    }
    let contents = OptionsItem::resolved(&page.contents, app);
    let named = OptionsItem::settings(&contents).into_iter().flat_map(|setting| [setting.setting(), setting.dependency()]).flatten();
    for name in named {
        if !SettingsRegistry::is_registered(app, name) {
            return Err(RegistrationError::UnknownSetting { name });
        }
    }
    for setting in OptionsItem::settings(&contents) {
        let allowed = setting.setting().and_then(|name| Some((name, SettingsRegistry::allowed(app, name)?)));
        if let Some((name, _)) = allowed.filter(|(_, allowed)| !setting.control().fits(allowed)) {
            return Err(RegistrationError::UnfitControl { name });
        }
    }
    let id = page.entry.id;
    let registered = app.default_global::<OptionsRegistry>().entries.entry(id).or_default();
    if registered.page.is_some() {
        return Err(RegistrationError::DuplicateOptionsPage { id });
    }
    registered.page = Some(page);
    Ok(())
}
