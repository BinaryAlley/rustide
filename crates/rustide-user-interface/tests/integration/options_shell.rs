//! [`OptionsShell`]: the shell with pages of a test feature in its options window, for the tests of specs/options/options-window.md.

use std::{cell::Cell, fs, path::PathBuf, rc::Rc, time::Duration};

use gpui::{App, Bounds, Modifiers, Pixels, SharedString, VisualTestContext};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, OptionsChoice, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, OptionsText, RegistrationError,
    Setting, SettingsRegistry, register_options_entry, register_options_page,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::file_command_shell::FileCommandShell;

/// A setting that is off until the user switches it on.
pub(crate) const IS_ON: Setting<bool> = Setting { name: "test.is-on", default: false, description: "Whether it is on." };

/// A setting that depends on [`IS_ON`], and is on until the user switches it off.
pub(crate) const IS_LOUD: Setting<bool> = Setting { name: "test.is-loud", default: true, description: "Whether it is loud." };

/// The label of a setting that is not implemented.
pub(crate) const PLANNED_LABEL: &str = "Make it round";

/// A setting in a group.
pub(crate) const IS_LARGE: Setting<bool> = Setting { name: "test.is-large", default: true, description: "Whether it is large." };

/// A setting that stands in the heading of a group.
pub(crate) const IS_TRACKING: Setting<bool> = Setting { name: "test.is-tracking", default: false, description: "Whether it tracks." };

/// A setting in the group with the heading [`IS_TRACKING`].
pub(crate) const IS_PRECISE: Setting<bool> = Setting { name: "test.is-precise", default: false, description: "Whether it tracks precisely." };

/// A setting that works after a restart only.
pub(crate) const IS_FAST: Setting<bool> = Setting { name: "test.is-fast", default: false, description: "Whether it is fast." };

/// A setting on the long page.
pub(crate) const IS_DEEP: Setting<bool> = Setting { name: "test.is-deep", default: false, description: "Whether it is deep." };

/// A setting on the page Last.
pub(crate) const IS_LATE: Setting<bool> = Setting { name: "test.is-late", default: false, description: "Whether it is late." };

/// A registered setting that is on no page.
pub(crate) const IS_HIDDEN: Setting<bool> = Setting { name: "test.is-hidden", default: true, description: "Whether it is hidden." };

/// A number from 2 to 40, as the test feature's settings with a number box hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct TestLevel(pub(crate) u8);

impl From<TestLevel> for u8 {
    fn from(level: TestLevel) -> Self {
        level.0
    }
}

impl TryFrom<u8> for TestLevel {
    type Error = String;

    fn try_from(level: u8) -> Result<Self, Self::Error> {
        if (2..=40).contains(&level) { Ok(Self(level)) } else { Err(format!("{level} is not from 2 to 40")) }
    }
}

/// How the test feature sounds, as its setting with a list holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum TestTone {
    /// Soft.
    Soft,
    /// Hard.
    Hard,
    /// Harder than hard.
    VeryHard,
}

/// A setting with a number box, on the page Boxes.
pub(crate) const LEVEL: Setting<TestLevel> = Setting { name: "test.level", default: TestLevel(10), description: "How high it is, from 2 to 40." };

/// A setting with a number box that depends on [`IS_LATE`].
pub(crate) const REACH: Setting<TestLevel> = Setting { name: "test.reach", default: TestLevel(5), description: "How far it reaches, from 2 to 40." };

/// A setting with a number box that stands below what fits in the window, on the page Sunk.
pub(crate) const DEPTH: Setting<TestLevel> = Setting { name: "test.depth", default: TestLevel(8), description: "How deep it is, from 2 to 40." };

/// A setting with a list, on the page Boxes.
pub(crate) const TONE: Setting<TestTone> = Setting { name: "test.tone", default: TestTone::Soft, description: "How it sounds." };

/// What the list of [`TONE`] shows for each value.
pub(crate) const TONES: &[OptionsChoice] = &[
    OptionsChoice { value: "soft", name: "Soft" },
    OptionsChoice { value: "hard", name: "Hard" },
    OptionsChoice { value: "very-hard", name: "Harder than anything else" },
];

/// The label of the number box of [`LEVEL`].
pub(crate) const LEVEL_LABEL: &str = "Level of the whole thing:";

/// The label of a number box that is not implemented.
pub(crate) const PLANNED_NUMBER_LABEL: &str = "Rounds:";

/// The label of a list that is not implemented.
pub(crate) const PLANNED_CHOICE_LABEL: &str = "Pick a shape:";

/// A description that needs several lines at any width the page has in the tests.
pub(crate) const LONG_DESCRIPTION: &str = "\
    This description goes on and on, so that it needs more than one line however wide the window is made by the person who \
    looks at it, because a text that is cut off at the right edge of the page helps nobody who wants to know what a \
    setting does before switching it on.";

/// How many lines stand above the long page's setting.
const FILLER_COUNT: usize = 80;

/// The shell with the options pages of a test feature and a settings file.
pub(crate) struct OptionsShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// How often the command of the page's button ran.
    pub(crate) run_count: Rc<Cell<usize>>,
    /// The folder that holds the folder of the settings; removed when the shell is dropped.
    folder: TempDir,
}

impl OptionsShell {
    /// Sets up the shell with the test feature's pages and no settings file.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_settings(&Value::Null)
    }

    /// Sets up the shell with the test feature's pages and a settings file that holds `settings`, which is read.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_settings(settings: &Value) -> Result<Self, String> {
        let shell = Self::unread(settings)?;
        shell.settle();
        Ok(shell)
    }

    /// Sets up the shell with the test feature's pages and a settings file that holds `settings` and has not been read yet. There is none when it is null.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn unread(settings: &Value) -> Result<Self, String> {
        Self::set_up(settings, false)
    }

    /// Sets up the shell with the test feature's pages and one more, Beta > Boxes, with number boxes and lists, and no settings file.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_boxes() -> Result<Self, String> {
        let shell = Self::set_up(&Value::Null, true)?;
        shell.settle();
        Ok(shell)
    }

    /// Sets up the shell as [`Self::with_boxes`] does, with one more page behind that one, Beta > Sunk, whose number box stands below what fits in the window.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_a_sunk_box() -> Result<Self, String> {
        let shell = Self::set_up(&Value::Null, true)?;
        shell.shell.context.update(register_sunk_page).map_err(|error| error.to_string())?;
        shell.settle();
        Ok(shell)
    }

    /// Sets up the shell as [`Self::unread`] does, with the page Boxes when it `has_boxes`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn set_up(settings: &Value, has_boxes: bool) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let settings_folder = folder.path().join("Rustide");
        fs::create_dir_all(&settings_folder).map_err(|error| error.to_string())?;
        if !settings.is_null() {
            fs::write(settings_folder.join("settings.json"), settings.to_string()).map_err(|error| error.to_string())?;
        }
        let shell = FileCommandShell::new()?;
        let run_count = Rc::new(Cell::new(0_usize));
        let counted = Rc::clone(&run_count);
        shell.context.update(|app| {
            let count = move |_: &_, _: &mut _| {
                counted.set(counted.get() + 1);
                Ok(())
            };
            CommandDispatcher::register(app, Command::new(CommandId::new("test.count"), "Count"), Some(Rc::new(count))).map_err(|error| error.to_string())?;
            for setting in [&IS_ON, &IS_LOUD, &IS_LARGE, &IS_TRACKING, &IS_PRECISE, &IS_FAST, &IS_DEEP, &IS_LATE, &IS_HIDDEN] {
                SettingsRegistry::register(app, setting).map_err(str::to_owned)?;
            }
            register_test_pages(app).map_err(|error| error.to_string())?;
            if has_boxes {
                register_boxes_page(app).map_err(|error| error.to_string())?;
            }
            SettingsRegistry::start(app, Some(settings_folder));
            Ok::<_, String>(())
        })?;
        Ok(Self { shell, run_count, folder })
    }

    /// Returns the path of the settings file.
    pub(crate) fn settings_file(&self) -> PathBuf {
        self.folder.path().join("Rustide").join("settings.json")
    }

    /// Returns what the settings file holds, or null when there is none.
    pub(crate) fn on_disk(&self) -> Value {
        fs::read(self.settings_file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Lets everything that waits happen, and enough time pass for changes to be written.
    pub(crate) fn settle(&self) {
        self.shell.context.run_until_parked();
        self.shell.context.executor().advance_clock(Duration::from_secs(10));
        self.shell.context.run_until_parked();
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as a person's action.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.shell.run(id, pairs)
    }

    /// Opens the options window at the page `page`.
    pub(crate) fn open_at(&self, page: &str) -> CommandOutcome {
        self.run("tools.options", &[("page", page)])
    }

    /// Gives `setting` the value `is_on` in the window.
    pub(crate) fn choose(&self, setting: &Setting<bool>, is_on: bool) -> CommandOutcome {
        self.run("options.set-value", &[("setting", setting.name), ("value", if is_on { "true" } else { "false" })])
    }

    /// Gives the control of the setting `name` on the page that is shown the value `value`: the text of a number box, or the value of a list.
    pub(crate) fn set(&self, name: &str, value: &str) -> CommandOutcome {
        self.run("options.set-value", &[("setting", name), ("value", value)])
    }

    /// Returns the field `field` of the control of the setting `name` on the page that is shown, or null.
    pub(crate) fn control_field(&self, name: &str, field: &str) -> Value {
        find(&Value::Array(flattened(&self.window_field("contents"))), "setting", name).get(field).cloned().unwrap_or_default()
    }

    /// Returns the number of `setting` that is in force.
    pub(crate) fn level_in_force(&self, setting: &Setting<TestLevel>) -> u8 {
        self.shell.context.read(|app| SettingsRegistry::get(app, setting)).0
    }

    /// Returns the state of the window, or null while it is closed.
    pub(crate) fn window_state(&self) -> Value {
        self.shell.state("options.window")
    }

    /// Returns the field `field` of the window's state.
    pub(crate) fn window_field(&self, field: &str) -> Value {
        self.window_state().get(field).cloned().unwrap_or_default()
    }

    /// Returns the tree's entry `id`.
    pub(crate) fn entry(&self, id: &str) -> Value {
        find(&self.window_field("tree"), "id", id)
    }

    /// Returns the control of `setting` on the page that is shown, or null when the page does not have it.
    pub(crate) fn control(&self, setting: &Setting<bool>) -> Value {
        find(&Value::Array(flattened(&self.window_field("contents"))), "setting", setting.name)
    }

    /// Returns the value that the control of `setting` shows, and whether it was changed and not yet confirmed.
    pub(crate) fn shown(&self, setting: &Setting<bool>) -> (Option<bool>, Option<bool>) {
        let control = self.control(setting);
        (control.get("value").and_then(Value::as_bool), control.get("isChanged").and_then(Value::as_bool))
    }

    /// Returns what `options.settings` says about `setting`.
    pub(crate) fn listed(&self, setting: &Setting<bool>) -> Value {
        find(&self.shell.state("options.settings"), "name", setting.name)
    }

    /// Returns the value of `setting` that is in force.
    pub(crate) fn in_force(&self, setting: &Setting<bool>) -> bool {
        self.shell.context.read(|app| SettingsRegistry::get(app, setting))
    }

    /// Opens the main window and then the options window at `page`, and returns both.
    ///
    /// # Panics
    ///
    /// Panics when not exactly one window opens for the options, which makes the test fail.
    pub(crate) fn open_windows(&mut self, page: &str) -> (VisualTestContext, VisualTestContext) {
        let main_window = self.shell.open_window();
        (main_window, self.open_window(page))
    }

    /// Opens the options window at `page` over the main window, which is open, and returns it.
    ///
    /// # Panics
    ///
    /// Panics when not exactly one window opens, which makes the test fail.
    #[expect(clippy::panic, reason = "a window that does not open must fail the test that works in it")]
    pub(crate) fn open_window(&self, page: &str) -> VisualTestContext {
        let before = self.shell.context.windows();
        let outcome = self.open_at(page);
        let mut opened = self.shell.context.windows().into_iter().filter(|handle| !before.contains(handle));
        let (Some(handle), None) = (opened.next(), opened.next()) else { panic!("not exactly one window opened: {outcome:?}") };
        let window = VisualTestContext::from_window(handle, &self.shell.context);
        window.run_until_parked();
        window
    }
}

/// Returns the entry of the list `list` whose `field` is `value`, or null.
pub(crate) fn find(list: &Value, field: &str, value: &str) -> Value {
    list.as_array().and_then(|all| all.iter().find(|entry| entry.get(field) == Some(&json!(value)))).cloned().unwrap_or_default()
}

/// Returns the items of a page's `contents` in their order, with those inside groups and in their headings.
pub(crate) fn flattened(contents: &Value) -> Vec<Value> {
    let mut all = Vec::new();
    for item in contents.as_array().into_iter().flatten() {
        all.push(item.clone());
        all.extend(item.get("heading").filter(|heading| heading.is_object()).cloned());
        all.extend(item.get("items").map_or_else(Vec::new, flattened));
    }
    all
}

/// Returns where the element with the debug selector `selector` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that needs it")]
pub(crate) fn drawn(window: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
    bounds_of(window, selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Returns where the element with the debug selector `selector` is drawn, if it is. gpui looks selectors up as static text, so the selector is leaked; a test
/// leaks a few short strings.
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &str) {
    let center = drawn(window, selector).center();
    window.simulate_click(center, Modifiers::none());
    window.run_until_parked();
}

/// Presses `keys`, one after the other.
pub(crate) fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Returns the entry `id` called `name` in the entry `parent`, at `place`.
pub(crate) fn entry_of(id: &'static str, name: &'static str, parent: Option<&'static str>, place: Option<u32>) -> OptionsEntry {
    OptionsEntry { id, name, parent, place: place.map(GroupPlace::new), search_words: &[] }
}

/// Registers the pages of the test feature: the section Alpha with the pages General and Restarting, the section Beta with the group Deep and its page Long and
/// then the page Last, and the section Gamma, of which only the names are announced.
///
/// # Errors
///
/// Returns why the pages could not be registered.
fn register_test_pages(app: &mut App) -> Result<(), RegistrationError> {
    for entry in [
        entry_of("alpha", "Alpha", None, Some(100)),
        entry_of("beta", "Beta", None, Some(200)),
        entry_of("beta.deep", "Deep", Some("beta"), Some(100)),
        entry_of("gamma", "Gamma", None, Some(300)),
        entry_of("gamma.general", "General", Some("gamma"), Some(100)),
    ] {
        register_options_entry(app, entry)?;
    }
    let general = vec![
        OptionsItem::Text(OptionsText::Fixed("What this page is about.")),
        OptionsItem::Setting(OptionsSetting::check_box(&IS_ON, "Switch it on").with_description(LONG_DESCRIPTION)),
        OptionsItem::Setting(OptionsSetting::check_box(&IS_LOUD, "Make it loud").depends_on(&IS_ON)),
        OptionsItem::Group {
            heading: Some(OptionsHeading::Text("Look")),
            items: vec![
                OptionsItem::Setting(OptionsSetting::check_box(&IS_LARGE, "Make it large")),
                OptionsItem::Setting(OptionsSetting::planned(PLANNED_LABEL).with_description("It is square so far.")),
            ],
        },
        OptionsItem::Group {
            heading: Some(OptionsHeading::CheckBox(OptionsSetting::check_box(&IS_TRACKING, "Track it"))),
            items: vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_PRECISE, "Track it precisely"))],
        },
        OptionsItem::Button { label: "Count", command: CommandId::new("test.count") },
        OptionsItem::Link { label: "Read more", command: CommandId::new("test.not-there") },
    ];
    let restarting = vec![OptionsItem::Setting(OptionsSetting::check_box(&IS_FAST, "Make it fast").requires_restart())];
    let filler = (0..FILLER_COUNT).map(|_| OptionsItem::Text(OptionsText::Fixed("One more line.")));
    let long = filler.chain([OptionsItem::Setting(OptionsSetting::check_box(&IS_DEEP, "Go deep"))]).collect();
    let last = vec![
        OptionsItem::Text(OptionsText::Following(Rc::new(|text_app| {
            SharedString::from(if SettingsRegistry::get(text_app, &IS_HIDDEN) { "It is hidden now." } else { "It is not hidden now." })
        }))),
        OptionsItem::Button { label: "Count again", command: CommandId::new("test.count") },
        OptionsItem::Setting(OptionsSetting::check_box(&IS_LATE, "Make it late")),
    ];
    for (entry, contents) in [
        (entry_of("alpha.general", "General", Some("alpha"), Some(100)), general),
        (entry_of("alpha.restarting", "Restarting", Some("alpha"), Some(200)), restarting),
        (entry_of("beta.deep.long", "Long", Some("beta.deep"), Some(100)), long),
        (entry_of("beta.last", "Last", Some("beta"), Some(200)), last),
    ] {
        register_options_page(app, OptionsPage { entry, contents })?;
    }
    Ok(())
}

/// Registers the settings with number boxes and lists and their page Beta > Boxes, behind the page Last: two lists, a check box, and three number boxes.
///
/// # Errors
///
/// Returns why the settings or the page could not be registered.
fn register_boxes_page(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &LEVEL).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &REACH).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &TONE).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let boxes = vec![
        OptionsItem::Setting(OptionsSetting::choice(&TONE, "Tone:", TONES)),
        OptionsItem::Setting(OptionsSetting::planned_choice(PLANNED_CHOICE_LABEL)),
        OptionsItem::Setting(OptionsSetting::planned("Keep it").indented()),
        OptionsItem::Setting(OptionsSetting::number(&LEVEL, LEVEL_LABEL)),
        OptionsItem::Setting(OptionsSetting::number(&REACH, "Reach:").depends_on(&IS_LATE)),
        OptionsItem::Setting(OptionsSetting::planned_number(PLANNED_NUMBER_LABEL)),
    ];
    register_options_page(app, OptionsPage { entry: entry_of("beta.boxes", "Boxes", Some("beta"), Some(300)), contents: boxes })
}

/// Registers the setting [`DEPTH`] and its page Beta > Sunk, behind the page Boxes: more lines than fit in the window, and below them a number box.
///
/// # Errors
///
/// Returns why the setting or the page could not be registered.
fn register_sunk_page(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &DEPTH).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let filler = (0..FILLER_COUNT).map(|_| OptionsItem::Text(OptionsText::Fixed("One more line.")));
    let sunk = filler.chain([OptionsItem::Setting(OptionsSetting::number(&DEPTH, "Depth:"))]).collect();
    register_options_page(app, OptionsPage { entry: entry_of("beta.sunk", "Sunk", Some("beta"), Some(400)), contents: sunk })
}
