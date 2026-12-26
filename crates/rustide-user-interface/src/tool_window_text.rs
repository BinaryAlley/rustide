//! The [`ToolWindowText`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Global, SharedString};
use rustide_commands::AgentPermission;

use crate::{AgentPermissions, LineFiles, TextSurfaceHandle, ToolWindowId, ToolWindowInUse};

/// Returns the name of the text that a tool window shows, or `None` while it shows none.
type TextName = Rc<dyn Fn(&App) -> Option<SharedString>>;

/// Returns what an agent needs to read the text that a tool window shows, or the one that was there when the window's navigation told this item.
type TextPermission = Rc<dyn Fn(Option<&str>, &App) -> Option<&'static AgentPermission>>;

/// Returns the files that the lines of the text belong to that a tool window shows, or `None` when its lines belong to none.
type TextFiles = Rc<dyn Fn(&App) -> Option<LineFiles>>;

/// The text that a tool window shows and that features can search, such as the chosen output of the Output window (QUICKFIND-036).
///
/// This is the text extension point of tool windows. Its contract:
///
/// - A tool window is registered with its [`crate::TextSurface`] ([`crate::RegisteredToolWindow::with_text`]). Features such as Quick Find then do there what
///   they do in a document, but for changing the text.
/// - The tool window can show one text after the other. It says what the one that is there is called, and that there is none, which closes nothing but leaves
///   nothing to search. It notifies its view when that changes.
/// - While the user works in the tool window and it has a text, the commands of such features are about that text, and about the active document otherwise
///   ([`Self::in_use`]). What an agent does is always about the active document.
/// - A tool window whose text can be sensitive says which permission an agent needs for the one that is there ([`Self::with_permission`]). A feature that gives
///   an agent something of the text, how much there is of it or what was found in it asks [`Self::check_reading`] first, and keeps the [`Self::permission`]
///   with what it found, because the tool window can show another text by the time an agent reads that.
/// - A tool window whose lines can be about files, such as the messages of a build, says which ([`Self::with_files`]). A feature that keeps something of such a
///   line keeps the file of it too, and asks [`crate::FileAccess::check_listed_text`] before it gives an agent the text, because the file can lie in a folder
///   that is closed to agents (OUTPUT-063).
#[derive(Clone)]
pub struct ToolWindowText {
    /// The text.
    surface: TextSurfaceHandle,
    /// What it is called.
    name: TextName,
    /// What an agent needs to read it.
    permission: TextPermission,
    /// Which files its lines belong to.
    files: TextFiles,
}

impl fmt::Debug for ToolWindowText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowText").field("surface", &self.surface).finish_non_exhaustive()
    }
}

/// The texts of the tool windows that registered one.
#[derive(Debug, Default)]
struct RegisteredTexts(BTreeMap<ToolWindowId, ToolWindowText>);

impl Global for RegisteredTexts {}

impl ToolWindowText {
    /// Creates the text that `surface` shows, which is called what `name` returns.
    pub fn new(surface: TextSurfaceHandle, name: impl Fn(&App) -> Option<SharedString> + 'static) -> Self {
        Self { surface, name: Rc::new(name), permission: Rc::new(|_, _| None), files: Rc::new(|_| None) }
    }

    /// Returns it with `permission` telling what an agent needs to read the text: the one that is there now, or, given an item that the tool window's
    /// navigation has told ([`crate::ToolWindowNavigation::selected_item`]), the one that the item is in. Without this everybody may read every text.
    #[must_use]
    pub fn with_permission(mut self, permission: impl Fn(Option<&str>, &App) -> Option<&'static AgentPermission> + 'static) -> Self {
        self.permission = Rc::new(permission);
        self
    }

    /// Returns it with `files` telling which files the lines of the text belong to that its surface has at that moment. Without this they belong to none.
    #[must_use]
    pub fn with_files(mut self, files: impl Fn(&App) -> Option<LineFiles> + 'static) -> Self {
        self.files = Rc::new(files);
        self
    }

    /// Returns the files that the lines of the text belong to that is there now, or `None` when they belong to none.
    pub fn files(&self, app: &App) -> Option<LineFiles> {
        (self.files)(app)
    }

    /// Returns what an agent needs to read the text that is there now, or `None` when everybody may.
    pub fn permission(&self, app: &App) -> Option<&'static AgentPermission> {
        (self.permission)(None, app)
    }

    /// Checks whether whoever asks right now may read the text that is there now.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of the text ([`AgentPermissions::check_reading`]).
    pub fn check_reading(&self, app: &App) -> Result<(), String> {
        self.permission(app).map_or(Ok(()), |needed| AgentPermissions::check_reading(app, needed))
    }

    /// Checks whether whoever asks right now may read `item`, which the navigation of the tool window `id` has told: it can say how long a text is.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of it.
    pub(crate) fn check_item(app: &App, id: ToolWindowId, item: &str) -> Result<(), String> {
        let permission = Self::of_tool_window(app, id).and_then(|text| (text.permission)(Some(item), app));
        permission.map_or(Ok(()), |needed| AgentPermissions::check_reading(app, needed))
    }

    /// Returns the text.
    pub const fn surface(&self) -> &TextSurfaceHandle {
        &self.surface
    }

    /// Returns what the text is called that is there now, or `None` while there is none.
    pub fn name(&self, app: &App) -> Option<SharedString> {
        (self.name)(app)
    }

    /// Returns the tool window that the user works in, if it shows a text.
    pub fn in_use(app: &App) -> Option<ToolWindowId> {
        ToolWindowInUse::current(app).filter(|id| Self::of_tool_window(app, *id).is_some_and(|text| text.name(app).is_some()))
    }

    /// Returns the text of the tool window `id`, if it was registered with one.
    pub fn of_tool_window(app: &App, id: ToolWindowId) -> Option<&Self> {
        app.try_global::<RegisteredTexts>()?.0.get(&id)
    }

    /// Returns the tool windows with a text, in the order of their identifiers.
    pub fn all(app: &App) -> impl Iterator<Item = (ToolWindowId, &Self)> {
        app.try_global::<RegisteredTexts>().into_iter().flat_map(|registered| &registered.0).map(|(id, text)| (*id, text))
    }

    /// Makes `text` that of the tool window `id`.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, text: Self) {
        app.default_global::<RegisteredTexts>().0.insert(id, text);
    }
}
