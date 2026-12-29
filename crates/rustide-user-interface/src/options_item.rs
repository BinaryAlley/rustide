//! The [`OptionsItem`] type.

use std::{fmt, rc::Rc};

use gpui::App;
use rustide_commands::CommandId;

use crate::{OptionsList, OptionsSetting, OptionsText, OptionsTextBox};

/// Returns the items that there are now.
pub type OptionsItemSource = Rc<dyn Fn(&App) -> Vec<OptionsItem>>;

/// Something on a page of the options window, in the place where it stands (OPTIONS-040, OPTIONS-041). The window draws it; a feature never does.
#[derive(Clone)]
pub enum OptionsItem {
    /// One or more lines of information.
    Text(OptionsText),
    /// A setting with its control.
    Setting(OptionsSetting),
    /// A frame around other items.
    Group {
        /// What stands in the frame's top line, if anything does.
        heading: Option<OptionsHeading>,
        /// The items inside, which can be groups again.
        items: Vec<Self>,
    },
    /// A button that runs a command. What the command changes about settings waits for OK, like any other change.
    Button {
        /// The text on it, which is not used twice on one page.
        label: &'static str,
        /// The command, run without arguments. While it is not implemented, the button is red, and while it cannot run, the button is disabled.
        command: CommandId,
    },
    /// A link that runs a command which opens something to read. A text right after it stands beside it.
    Link {
        /// The text, which is not used twice on one page.
        label: &'static str,
        /// The command, as for a button.
        command: CommandId,
    },
    /// A list whose rows the user can select, switch and change.
    List(OptionsList),
    /// A box for one line of text that is no setting.
    TextBox(OptionsTextBox),
    /// Items that follow something, such as what other features have registered. They are asked for each time the page is shown or read, so the answer comes
    /// from memory. What [`OptionsText::Following`] says about drawing the window again holds for them too.
    Following(OptionsItemSource),
}

/// What stands in the top line of a group's frame.
#[derive(Debug, Clone)]
pub enum OptionsHeading {
    /// A name.
    Text(&'static str),
    /// A check box. Everything in the group is disabled while it is off.
    CheckBox(OptionsSetting),
}

impl OptionsItem {
    /// Returns `items` as they are now, with those that follow something in their places. A setting that may not be on a page has no effect there.
    pub(crate) fn resolved(items: &[Self], app: &App) -> Vec<Self> {
        let resolve = |item: &Self| match item {
            Self::Following(source) => Self::resolved(&source(app), app),
            Self::Setting(setting) => vec![Self::Setting(setting.or_planned())],
            Self::Group { heading, items: inside } => {
                let heading = heading.clone().map(|shown| match shown {
                    OptionsHeading::CheckBox(setting) => OptionsHeading::CheckBox(setting.or_planned()),
                    OptionsHeading::Text(_) => shown,
                });
                vec![Self::Group { heading, items: Self::resolved(inside, app) }]
            }
            Self::Text(_) | Self::Button { .. } | Self::Link { .. } | Self::List(_) | Self::TextBox(_) => vec![item.clone()],
        };
        items.iter().flat_map(resolve).collect()
    }

    /// Returns every setting in `items`, which are resolved, in their order, with those in groups and in their headings.
    pub(crate) fn settings(items: &[Self]) -> Vec<OptionsSetting> {
        let mut settings = Vec::new();
        for item in items {
            match item {
                Self::Setting(setting) => settings.push(*setting),
                Self::Group { heading, items: inside } => {
                    if let Some(OptionsHeading::CheckBox(setting)) = heading {
                        settings.push(*setting);
                    }
                    settings.extend(Self::settings(inside));
                }
                Self::Text(_) | Self::Button { .. } | Self::Link { .. } | Self::List(_) | Self::TextBox(_) | Self::Following(_) => {}
            }
        }
        settings
    }

    /// Returns whether one of `items` does something: a setting that there is, or a button or link whose command `is_implemented` (OPTIONS-031).
    pub(crate) fn contains_working(items: &[Self], is_implemented: &dyn Fn(CommandId) -> bool) -> bool {
        items.iter().any(|item| match item {
            Self::Text(_) | Self::Following(_) => false,
            Self::Setting(setting) => setting.is_implemented(),
            Self::Group { heading, items: inside } => {
                matches!(heading, Some(OptionsHeading::CheckBox(setting)) if setting.is_implemented()) || Self::contains_working(inside, is_implemented)
            }
            Self::Button { command, .. } | Self::Link { command, .. } => is_implemented(*command),
            Self::List(list) => is_implemented(list.select),
            Self::TextBox(text_box) => is_implemented(text_box.command),
        })
    }

    /// Returns whether `items` hold texts and nothing that could work.
    pub(crate) fn are_texts(items: &[Self]) -> bool {
        !items.is_empty()
            && items.iter().all(|item| match item {
                Self::Text(_) => true,
                Self::Group { heading, items: inside } => !matches!(heading, Some(OptionsHeading::CheckBox(_))) && Self::are_texts(inside),
                Self::Setting(_) | Self::Button { .. } | Self::Link { .. } | Self::List(_) | Self::TextBox(_) | Self::Following(_) => false,
            })
    }
}

impl fmt::Debug for OptionsItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => formatter.debug_tuple("Text").field(text).finish(),
            Self::Setting(setting) => formatter.debug_tuple("Setting").field(setting).finish(),
            Self::Group { heading, items } => formatter.debug_struct("Group").field("heading", heading).field("items", items).finish(),
            Self::Button { label, command } => formatter.debug_struct("Button").field("label", label).field("command", command).finish(),
            Self::Link { label, command } => formatter.debug_struct("Link").field("label", label).field("command", command).finish(),
            Self::List(list) => formatter.debug_struct("List").field("name", &list.name).finish_non_exhaustive(),
            Self::TextBox(text_box) => formatter.debug_struct("TextBox").field("name", &text_box.name).finish_non_exhaustive(),
            Self::Following(_) => formatter.write_str("Following"),
        }
    }
}
