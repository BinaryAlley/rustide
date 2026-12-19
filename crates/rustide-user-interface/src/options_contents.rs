//! The [`ShownItem`] type: what is on the page of the options window that is shown, as it is now.

use std::collections::BTreeMap;

use gpui::{App, SharedString};
use rustide_commands::CommandId;
use serde_json::{Value, json};

use crate::{CommandDispatcher, OptionsHeading, OptionsItem, OptionsSetting, SettingsRegistry};

/// Something on the page that is shown. The window draws these and automation reads them, so that the two never disagree (OPTIONS-083).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShownItem {
    /// A text.
    Text(SharedString),
    /// A check box.
    CheckBox(ShownCheckBox),
    /// A frame around other items.
    Group {
        /// What stands in its top line.
        heading: Option<ShownHeading>,
        /// The items inside.
        items: Vec<Self>,
    },
    /// A button.
    Button(ShownButton),
    /// A link.
    Link(ShownButton),
}

/// What stands in the top line of a group that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShownHeading {
    /// A name.
    Text(&'static str),
    /// A check box.
    CheckBox(ShownCheckBox),
}

/// A check box that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownCheckBox {
    /// What the page says about it.
    pub(crate) declared: OptionsSetting,
    /// Whether it is ticked; `None` while its setting does not exist yet.
    pub(crate) value: Option<bool>,
    /// Whether OK would change the setting.
    pub(crate) is_changed: bool,
    /// Whether it can be switched now.
    pub(crate) is_enabled: bool,
}

/// A button or link that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownButton {
    /// The text on it.
    pub(crate) label: &'static str,
    /// The command it runs.
    pub(crate) command: CommandId,
    /// Whether the command can run now.
    pub(crate) is_enabled: bool,
    /// Whether the command does something at all.
    pub(crate) is_implemented: bool,
}

/// A control that is shown, which the keyboard can reach while it does something.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ShownControl<'item> {
    /// A check box.
    CheckBox(&'item ShownCheckBox),
    /// A button or a link.
    Button(&'item ShownButton),
}

impl ShownItem {
    /// Returns `contents` as they are now, with the values that the user has `chosen` in the window, by the settings' names.
    pub(crate) fn of(contents: &[OptionsItem], chosen: &BTreeMap<&'static str, Value>, app: &App) -> Vec<Self> {
        ItemReader { chosen, app, switches: BTreeMap::new() }.items(contents, true)
    }

    /// Returns every control in `items`, from top to bottom.
    pub(crate) fn controls(items: &[Self]) -> Vec<ShownControl<'_>> {
        let mut controls = Vec::new();
        for item in items {
            match item {
                Self::Text(_) => {}
                Self::CheckBox(check_box) => controls.push(ShownControl::CheckBox(check_box)),
                Self::Group { heading, items: inside } => {
                    if let Some(ShownHeading::CheckBox(check_box)) = heading {
                        controls.push(ShownControl::CheckBox(check_box));
                    }
                    controls.extend(Self::controls(inside));
                }
                Self::Button(button) | Self::Link(button) => controls.push(ShownControl::Button(button)),
            }
        }
        controls
    }

    /// Returns it as agents read it.
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Text(text) => json!({ "kind": "text", "text": text.as_ref() }),
            Self::CheckBox(check_box) => check_box.to_json(),
            Self::Group { heading, items } => {
                let heading = match heading {
                    None => Value::Null,
                    Some(ShownHeading::Text(name)) => json!(name),
                    Some(ShownHeading::CheckBox(check_box)) => check_box.to_json(),
                };
                json!({ "kind": "group", "heading": heading, "items": items.iter().map(Self::to_json).collect::<Vec<_>>() })
            }
            Self::Button(button) => button.to_json("button"),
            Self::Link(button) => button.to_json("link"),
        }
    }
}

impl ShownCheckBox {
    /// Returns it as agents read it. No check box has wrong input, so there is never a message about that.
    fn to_json(&self) -> Value {
        let mut state = json!({
            "kind": "check-box",
            "setting": self.declared.setting(),
            "label": self.declared.label(),
            "description": self.description(),
            "value": self.value,
            "isChanged": self.is_changed,
            "isEnabled": self.is_enabled,
            "isImplemented": self.declared.is_implemented(),
            "requiresRestart": self.declared.is_restart_required(),
            "message": null,
        });
        if let Some(fields) = state.as_object_mut().filter(|_| self.declared.is_new()) {
            fields.insert("isNew".to_owned(), Value::Bool(true));
        }
        state
    }

    /// Returns the text below the label, if there is one.
    pub(crate) fn description(&self) -> Option<SharedString> {
        let description = self.declared.description()?;
        Some(self.declared.unneeded_note().map_or_else(|| SharedString::new_static(description), |note| format!("{description} {note}").into()))
    }
}

impl ShownButton {
    /// Returns it as agents read it, as a control of the kind `kind`.
    fn to_json(&self, kind: &str) -> Value {
        json!({
            "kind": kind,
            "label": self.label,
            "command": self.command.as_str(),
            "isEnabled": self.is_enabled,
            "isImplemented": self.is_implemented,
        })
    }
}

impl ShownControl<'_> {
    /// Returns whether it does something now, so that the focus stops at it (OPTIONS-065).
    pub(crate) const fn is_usable(self) -> bool {
        match self {
            Self::CheckBox(check_box) => check_box.is_enabled,
            Self::Button(button) => button.is_enabled && button.is_implemented,
        }
    }
}

/// Works out what is shown for the items of one page.
struct ItemReader<'page> {
    /// What the user has chosen in the window, by the settings' names.
    chosen: &'page BTreeMap<&'static str, Value>,
    /// The application.
    app: &'page App,
    /// Whether each check box read so far is enabled and ticked, by its setting's name.
    switches: BTreeMap<&'static str, bool>,
}

impl ItemReader<'_> {
    /// Returns what is shown for `items`, which can be used only while `is_allowed`.
    fn items(&mut self, items: &[OptionsItem], is_allowed: bool) -> Vec<ShownItem> {
        items.iter().flat_map(|item| self.item(item, is_allowed)).collect()
    }

    /// Returns what is shown for `item`, which can be used only while `is_allowed`.
    fn item(&mut self, item: &OptionsItem, is_allowed: bool) -> Vec<ShownItem> {
        let shown = match item {
            OptionsItem::Text(text) => ShownItem::Text(text.now(self.app)),
            OptionsItem::Following(items) => return self.items(&items(self.app), is_allowed),
            OptionsItem::Setting(setting) => ShownItem::CheckBox(self.check_box(*setting, is_allowed)),
            OptionsItem::Group { heading: None, items } => ShownItem::Group { heading: None, items: self.items(items, is_allowed) },
            OptionsItem::Group { heading: Some(OptionsHeading::Text(name)), items } => {
                ShownItem::Group { heading: Some(ShownHeading::Text(name)), items: self.items(items, is_allowed) }
            }
            OptionsItem::Group { heading: Some(OptionsHeading::CheckBox(setting)), items } => {
                let heading = self.check_box(*setting, is_allowed);
                let is_on = heading.is_enabled && heading.value == Some(true);
                ShownItem::Group { items: self.items(items, is_on), heading: Some(ShownHeading::CheckBox(heading)) }
            }
            OptionsItem::Button { label, command } => ShownItem::Button(self.button(label, *command, is_allowed)),
            OptionsItem::Link { label, command } => ShownItem::Link(self.button(label, *command, is_allowed)),
        };
        vec![shown]
    }

    /// Returns what is shown for `declared`.
    fn check_box(&mut self, declared: OptionsSetting, is_allowed: bool) -> ShownCheckBox {
        let value = declared.setting().and_then(|name| self.value(name));
        let is_on = declared.dependency().is_none_or(|name| self.switches.get(name).copied().unwrap_or_else(|| self.value(name) == Some(true)));
        let is_changed = declared.setting().is_some_and(|name| {
            let chosen = self.chosen.get(name);
            chosen.is_some() && chosen != SettingsRegistry::value_in_force(self.app, name).as_ref()
        });
        let value = value.map(|is_ticked| is_ticked && declared.is_implemented());
        let is_enabled = declared.is_implemented() && value.is_some() && is_allowed && is_on;
        if let Some(name) = declared.setting() {
            self.switches.insert(name, is_enabled && value == Some(true));
        }
        ShownCheckBox { declared, value, is_changed, is_enabled }
    }

    /// Returns what is shown for the button or link labelled `label` that runs `command`.
    fn button(&self, label: &'static str, command: CommandId, is_allowed: bool) -> ShownButton {
        let is_enabled = is_allowed && CommandDispatcher::is_enabled(self.app, command);
        ShownButton { label, command, is_enabled, is_implemented: CommandDispatcher::is_implemented(self.app, command) }
    }

    /// Returns whether the setting `name` is shown as on: what the user has chosen, or else what is in force (OPTIONS-043).
    fn value(&self, name: &str) -> Option<bool> {
        self.chosen.get(name).cloned().or_else(|| SettingsRegistry::value_in_force(self.app, name))?.as_bool()
    }
}
