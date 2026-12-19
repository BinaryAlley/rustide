//! The errors of this crate.

use rustide_commands::CommandError;

/// Why a docking layout change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DockingError {
    /// No tool window with this identifier is in the layout or registered.
    #[error("no tool window is called {id}")]
    UnknownToolWindow {
        /// The identifier.
        id: String,
    },
    /// No tab group has this number.
    #[error("no tab group has the number {group}")]
    UnknownGroup {
        /// The group's number.
        group: u32,
    },
    /// The tool window floats, so it cannot be auto-hidden (DOCK-010: a floating window has no pin).
    #[error("the tool window {id} is floating and cannot be auto-hidden")]
    NotDocked {
        /// The tool window's identifier.
        id: String,
    },
    /// A dock target written as text cannot be read.
    #[error("{text} is not a dock target; write edge:<side>, group:<number>:center, group:<number>:inside:<side> or group:<number>:outside:<side>")]
    InvalidTarget {
        /// The text.
        text: String,
    },
    /// A split path does not lead to a split with a child after the given index.
    #[error("there is no splitter {index} in the split at {path}")]
    UnknownSplitter {
        /// The split's path, child indexes from the root separated by `/`.
        path: String,
        /// The index of the child before the splitter.
        index: usize,
    },
}

/// Why a number is no limit for the width of a document tab (DOCWELL-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a document tab cannot be limited to {width} pixels; write a whole number from {smallest} to {largest}")]
pub(crate) struct TabWidthError {
    /// The number.
    pub(crate) width: u16,
    /// The smallest limit there is.
    pub(crate) smallest: u16,
    /// The largest limit there is.
    pub(crate) largest: u16,
}

/// Why a document well change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    /// No document with this path is open.
    #[error("no open document has the path {path}")]
    NotOpen {
        /// The path.
        path: String,
    },
    /// The command acts on the active document, and no document is open.
    #[error("no document is open")]
    NoDocument,
    /// No registered document editor can open the file.
    #[error("no editor in Rustide can open {path} yet")]
    NoEditor {
        /// The file's path.
        path: String,
    },
    /// A tab cannot move to this index: there are not that many tabs.
    #[error("tab index {index} is past the last tab; {count} documents are open")]
    TabIndexOutOfRange {
        /// The rejected index.
        index: usize,
        /// How many documents are open.
        count: usize,
    },
    /// The save prompt is open, so nothing else may close until it is answered (EDITOR-121).
    #[error("the save prompt is open; answer it first")]
    SavePromptOpen,
    /// The save prompt was answered while it was not open.
    #[error("no save prompt is open")]
    NoSavePrompt,
    /// The answer is not one the save prompt takes.
    #[error("{answer} is not an answer to the save prompt; write save, dont-save or cancel")]
    UnknownSaveAnswer {
        /// The rejected answer.
        answer: String,
    },
}

/// Why a feature could not register what it adds to the shell, and the contract of the function in which it does that.
///
/// Every feature has one such function, `register_<feature>(app, services...) -> Result<(), RegistrationError>`, named after the feature. It gets the services
/// the feature needs and registers everything the feature brings: commands, states, tool windows, document editors, and groups of menu rows, toolbar buttons
/// and status bar items. Adding the feature to an application is one call; without that call, nothing of the feature is left and the rest keeps working.
///
/// When the function is called, a feature may rely on this:
///
/// - The shell's commands and states, the docking commands, the theme and the services it is given are there.
/// - A command that the shell lists as a placeholder ([`crate::CommandDispatcher::register_placeholder`]) gives way to the feature's command of the same id, in
///   every menu that lists it.
/// - It is called once, and the shortcuts are bound and the main window opens after every feature is registered.
///
/// It must not rely on this:
///
/// - That another feature is registered, or registers before or after it. A menu row may name a command, and a menu group a submenu, that another feature
///   brings.
/// - That there is a window, or ever will be one: headless, none opens.
/// - That a solution or a document is open.
///
/// After an error, what was registered before it stays registered. Two registrations under one id are a mistake in the program, so the application does not
/// start.
///
/// # Examples
///
/// ```
/// use std::rc::Rc;
///
/// use gpui::App;
/// use rustide_commands::{Command, CommandId, MenuItem};
/// use rustide_user_interface::{
///     CommandDispatcher, GroupPlace, MenuGroup, RegistrationError, StatusBarGroup, StatusBarItem,
///     StatusBarSide, StatusMessage, register_menu_group, register_status_bar_group,
/// };
///
/// /// Analyze > Greet.
/// const GREET: CommandId = CommandId::new("greeting.greet");
///
/// /// Registers the greeting feature.
/// pub fn register_greeting(app: &mut App) -> Result<(), RegistrationError> {
///     let greet = Command::new(GREET, "Greet").with_shortcut("Ctrl+Alt+Shift+G");
///     CommandDispatcher::register(
///         app,
///         greet,
///         Some(Rc::new(|_, handler_app| {
///             StatusMessage::set(handler_app, "Hello");
///             Ok(())
///         })),
///     )?;
///     let place = GroupPlace::new(100);
///     register_menu_group(
///         app,
///         MenuGroup {
///             id: "greeting.greet",
///             menu: &["Analyze"],
///             place,
///             items: vec![MenuItem::Command(GREET)],
///         },
///     )?;
///     let items = Rc::new(|_: &App| vec![StatusBarItem::new("Greeter").with_command(GREET)]);
///     register_status_bar_group(
///         app,
///         StatusBarGroup { id: "greeting.greet", side: StatusBarSide::Right, place, items },
///     )
/// }
///
/// let context = gpui::TestAppContext::single();
/// assert_eq!(context.update(register_greeting), Ok(()));
/// assert!(context.read(|app| CommandDispatcher::is_implemented(app, GREET)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationError {
    /// A command could not be registered.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// A state with this identifier is already registered.
    #[error("a state with the id {id} is already registered")]
    DuplicateState {
        /// The identifier.
        id: &'static str,
    },
    /// A group of the same kind with this identifier is already registered.
    #[error("a group with the id {id} is already registered")]
    DuplicateGroup {
        /// The identifier.
        id: &'static str,
    },
    /// An output with this name is already registered.
    #[error("an output named {name} is already registered")]
    DuplicateOutput {
        /// The name.
        name: &'static str,
    },
    /// The Error List has a source with this name already.
    #[error("the Error List already has a source named {name}")]
    DuplicateErrorListSource {
        /// The name.
        name: &'static str,
    },
    /// A setting with this name is already registered.
    #[error("a setting named {name} is already registered")]
    DuplicateSetting {
        /// The name.
        name: &'static str,
    },
    /// The menu strip has no menu with this title.
    #[error("the menu strip has no menu titled `{menu}`")]
    UnknownMenu {
        /// The title; empty when the path names no menu at all.
        menu: &'static str,
    },
}
