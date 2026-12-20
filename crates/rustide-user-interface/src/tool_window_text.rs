//! The [`ToolWindowText`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Global, SharedString};

use crate::{TextSurfaceHandle, ToolWindowId, ToolWindowInUse};

/// Returns the name of the text that a tool window shows, or `None` while it shows none.
type TextName = Rc<dyn Fn(&App) -> Option<SharedString>>;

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
#[derive(Clone)]
pub struct ToolWindowText {
    /// The text.
    surface: TextSurfaceHandle,
    /// What it is called.
    name: TextName,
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
        Self { surface, name: Rc::new(name) }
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
