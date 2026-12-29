//! The [`ShownItem`] type: what is on the page of the options window that is shown, as it is now.

use std::collections::BTreeMap;

use gpui::{App, SharedString};
use rustide_commands::CommandId;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, OptionsChoice, OptionsHeading, OptionsItem, OptionsList, OptionsListRow, OptionsSetting, OptionsTextBox, SettingsRegistry,
    allowed_values::AllowedValues, options_control::OptionsControl,
};

/// Something on the page that is shown. The window draws these and automation reads them, so that the two never disagree (OPTIONS-083).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShownItem {
    /// A text.
    Text(SharedString),
    /// A check box.
    CheckBox(ShownCheckBox),
    /// A box for a number.
    Number(ShownNumber),
    /// A drop-down box with a list.
    Choice(ShownChoice),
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
    /// A list.
    List(ShownList),
    /// A box for a text.
    TextBox(ShownTextBox),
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

/// A box for a number that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownNumber {
    /// What the page says about it.
    pub(crate) declared: OptionsSetting,
    /// What stands in the box; `None` while its setting does not exist yet.
    pub(crate) text: Option<SharedString>,
    /// The smallest and the largest number that the setting takes; `None` while it does not exist yet.
    pub(crate) limits: Option<(i64, i64)>,
    /// Whether what stands in the box is no number that the setting takes (OPTIONS-054).
    pub(crate) is_wrong: bool,
    /// Whether OK would change the setting, or would if the input were right.
    pub(crate) is_changed: bool,
    /// Whether it can be changed now.
    pub(crate) is_enabled: bool,
}

/// A drop-down box with a list that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownChoice {
    /// What the page says about it.
    pub(crate) declared: OptionsSetting,
    /// The entries of the list.
    pub(crate) choices: &'static [OptionsChoice],
    /// The entry that is chosen; `None` while its setting does not exist yet.
    pub(crate) chosen: Option<OptionsChoice>,
    /// Whether OK would change the setting.
    pub(crate) is_changed: bool,
    /// Whether another entry can be chosen now.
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

/// A list that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownList {
    /// What the feature says about it.
    pub(crate) list: OptionsList,
    /// The buttons above it, each with the name of its icon.
    pub(crate) tools: Vec<(&'static str, ShownButton)>,
    /// Whether its rows can be selected now.
    pub(crate) is_enabled: bool,
    /// Whether selecting a row does something at all.
    pub(crate) is_implemented: bool,
}

/// A box for a text that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownTextBox {
    /// What the feature says about it.
    pub(crate) text_box: OptionsTextBox,
    /// The buttons after it.
    pub(crate) buttons: Vec<ShownButton>,
    /// Whether the user can type into it now.
    pub(crate) is_enabled: bool,
    /// Whether what is typed does something at all.
    pub(crate) is_implemented: bool,
}

/// A control that is shown, which the keyboard can reach while it does something.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ShownControl<'item> {
    /// A check box.
    CheckBox(&'item ShownCheckBox),
    /// A box for a number.
    Number(&'item ShownNumber),
    /// A drop-down box with a list.
    Choice(&'item ShownChoice),
    /// A button or a link.
    Button(&'item ShownButton),
    /// A list.
    List(&'item ShownList),
    /// A box for a text.
    TextBox(&'item ShownTextBox),
}

impl ShownItem {
    /// Returns `contents` as they are now, with the values that the user has `chosen` in the window and the `wrong_texts` that stand in its boxes for numbers,
    /// both by the settings' names.
    pub(crate) fn of(contents: &[OptionsItem], chosen: &BTreeMap<&'static str, Value>, wrong_texts: &BTreeMap<&'static str, String>, app: &App) -> Vec<Self> {
        ItemReader { chosen, wrong_texts, app, switches: BTreeMap::new() }.items(contents, true)
    }

    /// Returns every control in `items`, from top to bottom.
    pub(crate) fn controls(items: &[Self]) -> Vec<ShownControl<'_>> {
        let mut controls = Vec::new();
        for item in items {
            match item {
                Self::Text(_) => {}
                Self::CheckBox(check_box) => controls.push(ShownControl::CheckBox(check_box)),
                Self::Number(number) => controls.push(ShownControl::Number(number)),
                Self::Choice(choice) => controls.push(ShownControl::Choice(choice)),
                Self::Group { heading, items: inside } => {
                    if let Some(ShownHeading::CheckBox(check_box)) = heading {
                        controls.push(ShownControl::CheckBox(check_box));
                    }
                    controls.extend(Self::controls(inside));
                }
                Self::Button(button) | Self::Link(button) => controls.push(ShownControl::Button(button)),
                Self::List(list) => {
                    controls.extend(list.tools.iter().map(|(_, tool)| ShownControl::Button(tool)));
                    controls.push(ShownControl::List(list));
                }
                Self::TextBox(text_box) => {
                    controls.push(ShownControl::TextBox(text_box));
                    controls.extend(text_box.buttons.iter().map(ShownControl::Button));
                }
            }
        }
        controls
    }

    /// Returns it as agents read it.
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Text(text) => json!({ "kind": "text", "text": text.as_ref() }),
            Self::CheckBox(check_box) => check_box.to_json(),
            Self::Number(number) => number.to_json(),
            Self::Choice(choice) => choice.to_json(),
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
            Self::List(list) => list.to_json(),
            Self::TextBox(text_box) => text_box.to_json(),
        }
    }
}

impl ShownCheckBox {
    /// Returns it as agents read it. No check box has wrong input, so there is never a message about that.
    fn to_json(&self) -> Value {
        let mut state = setting_state(&self.declared, &json!(self.value), (self.is_changed, self.is_enabled), None);
        if let Some(fields) = state.as_object_mut().filter(|_| self.declared.is_new()) {
            fields.insert("isNew".to_owned(), Value::Bool(true));
        }
        state
    }
}

impl ShownNumber {
    /// Returns the number that `text` stands for, if it is one that a setting with the `limits` takes.
    pub(crate) fn number_of(text: &str, (minimum, maximum): (i64, i64)) -> Option<i64> {
        text.parse::<i64>().ok().filter(|number| (minimum..=maximum).contains(number))
    }

    /// Returns the number that is one more than the one in the box, or one less unless it `is_up`, and never outside the limits (OPTIONS-044). There is none
    /// while the box has no arrows, cannot be changed or holds no number.
    pub(crate) fn step(&self, is_up: bool) -> Option<i64> {
        let (minimum, maximum) = self.limits.filter(|_| self.is_enabled && self.declared.unit().is_some())?;
        let number = self.text.as_ref()?.parse::<i64>().ok()?;
        Some(number.saturating_add(if is_up { 1 } else { -1 }).clamp(minimum, maximum))
    }

    /// Returns what is said below the box while its input is wrong (OPTIONS-054).
    pub(crate) fn message(&self) -> Option<String> {
        let (minimum, maximum) = self.limits.filter(|_| self.is_wrong)?;
        Some(format!("Enter a whole number from {minimum} to {maximum}."))
    }

    /// Returns it as agents read it: with its limits, and as its value the number, or the text as it was typed while that is wrong.
    fn to_json(&self) -> Value {
        let number = self.text.as_deref().zip(self.limits).and_then(|(text, limits)| Self::number_of(text, limits));
        let value = number.map_or_else(|| json!(self.text.as_deref()), |right| json!(right));
        let mut state = setting_state(&self.declared, &value, (self.is_changed, self.is_enabled), self.message().as_deref());
        if let Some(fields) = state.as_object_mut() {
            fields.insert("minimum".to_owned(), json!(self.limits.map(|(minimum, _)| minimum)));
            fields.insert("maximum".to_owned(), json!(self.limits.map(|(_, maximum)| maximum)));
            fields.insert("unit".to_owned(), json!(self.declared.unit()));
        }
        state
    }
}

impl ShownChoice {
    /// Returns it as agents read it: with the value that is chosen, and every entry of its list with its value and its name.
    fn to_json(&self) -> Value {
        let mut state = setting_state(&self.declared, &json!(self.chosen.map(|choice| choice.value)), (self.is_changed, self.is_enabled), None);
        if let Some(fields) = state.as_object_mut() {
            let entries: Vec<Value> = self.choices.iter().map(|choice| json!({ "value": choice.value, "name": choice.name })).collect();
            fields.insert("choices".to_owned(), Value::Array(entries));
        }
        state
    }
}

/// Returns the text below the label of `declared`, if there is one.
pub(crate) fn description_of(declared: &OptionsSetting) -> Option<SharedString> {
    let description = declared.description()?;
    Some(declared.unneeded_note().map_or_else(|| SharedString::new_static(description), |note| format!("{description} {note}").into()))
}

/// Returns what agents read about every control of a setting: what `declared` says, its `value`, whether it is changed and enabled, and the `message`
/// about wrong input, if there is one.
fn setting_state(declared: &OptionsSetting, value: &Value, (is_changed, is_enabled): (bool, bool), message: Option<&str>) -> Value {
    json!({
        "kind": declared.control().kind(),
        "setting": declared.setting(),
        "label": declared.label(),
        "description": description_of(declared),
        "value": value,
        "isChanged": is_changed,
        "isEnabled": is_enabled,
        "isImplemented": declared.is_implemented(),
        "requiresRestart": declared.is_restart_required(),
        "message": message,
    })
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

impl ShownList {
    /// Returns whether a row can be selected.
    pub(crate) const fn is_usable(&self) -> bool {
        self.is_enabled && self.is_implemented && !self.list.rows.is_empty()
    }

    /// Returns it as agents read it: of each row only what the feature tells them.
    fn to_json(&self) -> Value {
        let row = |(index, row): (usize, &OptionsListRow)| {
            json!({
                "id": row.id,
                "text": row.told.as_ref(),
                "isChecked": self.list.switch.map(|_| row.is_checked),
                "isSelected": self.list.selected_index() == Some(index),
            })
        };
        json!({
            "kind": "list",
            "label": self.list.label,
            "rows": self.list.rows.iter().enumerate().map(row).collect::<Vec<_>>(),
            "tools": self.tools.iter().map(|(_, tool)| tool.to_json("button")).collect::<Vec<_>>(),
            "isEnabled": self.is_enabled,
            "isImplemented": self.is_implemented,
        })
    }
}

impl ShownTextBox {
    /// Returns it as agents read it: with its text only as far as the feature tells it to them.
    fn to_json(&self) -> Value {
        json!({
            "kind": "text-box",
            "label": self.text_box.label,
            "value": self.text_box.told,
            "isWithheld": self.text_box.told.is_none(),
            "buttons": self.buttons.iter().map(|button| button.to_json("button")).collect::<Vec<_>>(),
            "isEnabled": self.is_enabled,
            "isImplemented": self.is_implemented,
            "message": self.text_box.message,
        })
    }
}

impl<'item> ShownControl<'item> {
    /// Returns whether it does something now, so that the focus stops at it (OPTIONS-065).
    pub(crate) const fn is_usable(self) -> bool {
        match self {
            Self::CheckBox(check_box) => check_box.is_enabled,
            Self::Number(number) => number.is_enabled,
            Self::Choice(choice) => choice.is_enabled,
            Self::Button(button) => button.is_enabled && button.is_implemented,
            Self::List(list) => list.is_usable(),
            Self::TextBox(text_box) => text_box.is_enabled,
        }
    }

    /// Returns what the page says about the setting that it shows; `None` for everything that shows none.
    pub(crate) const fn declared(self) -> Option<&'item OptionsSetting> {
        match self {
            Self::CheckBox(check_box) => Some(&check_box.declared),
            Self::Number(number) => Some(&number.declared),
            Self::Choice(choice) => Some(&choice.declared),
            Self::Button(_) | Self::List(_) | Self::TextBox(_) => None,
        }
    }
}

/// Works out what is shown for the items of one page.
struct ItemReader<'page> {
    /// What the user has chosen in the window, by the settings' names.
    chosen: &'page BTreeMap<&'static str, Value>,
    /// What stands in the boxes for numbers and is no number of their settings, by the settings' names.
    wrong_texts: &'page BTreeMap<&'static str, String>,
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
            OptionsItem::Setting(setting) => match setting.control() {
                OptionsControl::CheckBox => ShownItem::CheckBox(self.check_box(*setting, is_allowed)),
                OptionsControl::Number => ShownItem::Number(self.number(*setting, is_allowed)),
                OptionsControl::Choice(choices) => ShownItem::Choice(self.choice(*setting, choices, is_allowed)),
            },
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
            OptionsItem::List(list) => ShownItem::List(ShownList {
                tools: list.tools.iter().map(|tool| (tool.icon, self.button(tool.label, tool.command, is_allowed))).collect(),
                is_enabled: is_allowed,
                is_implemented: CommandDispatcher::is_implemented(self.app, list.select),
                list: list.clone(),
            }),
            OptionsItem::TextBox(text_box) => {
                let is_implemented = CommandDispatcher::is_implemented(self.app, text_box.command);
                ShownItem::TextBox(ShownTextBox {
                    buttons: text_box.buttons.iter().map(|(label, command)| self.button(label, *command, is_allowed)).collect(),
                    is_enabled: is_allowed && is_implemented && text_box.is_enabled,
                    is_implemented,
                    text_box: text_box.clone(),
                })
            }
        };
        vec![shown]
    }

    /// Returns what is shown for `declared`.
    fn check_box(&mut self, declared: OptionsSetting, is_allowed: bool) -> ShownCheckBox {
        let value = declared.setting().and_then(|name| self.is_on(name));
        let value = value.map(|is_ticked| is_ticked && declared.is_implemented());
        let is_enabled = declared.is_implemented() && value.is_some() && is_allowed && self.is_dependency_on(&declared);
        if let Some(name) = declared.setting() {
            self.switches.insert(name, is_enabled && value == Some(true));
        }
        ShownCheckBox { declared, value, is_changed: self.is_changed(&declared), is_enabled }
    }

    /// Returns what is shown for the box for a number `declared`: what the user typed while that is wrong, or else the number of the setting. Wrong input
    /// counts only while the box can be changed, so one that nobody can correct shows the number of its setting and has nothing wrong (OPTIONS-054).
    fn number(&self, declared: OptionsSetting, is_allowed: bool) -> ShownNumber {
        let name = declared.setting();
        let limits = name.and_then(|name| match SettingsRegistry::allowed(self.app, name)? {
            AllowedValues::Number { minimum, maximum } => Some((minimum, maximum)),
            AllowedValues::Boolean | AllowedValues::Choice(_) | AllowedValues::Text => None,
        });
        let can_change = declared.is_implemented() && is_allowed && self.is_dependency_on(&declared);
        let wrong_text = name.and_then(|name| self.wrong_texts.get(name)).filter(|_| can_change);
        let number = name.and_then(|name| self.value(name)).and_then(|value| value.as_i64());
        let typed = wrong_text.map(|text| SharedString::from(text.clone()));
        let text = typed.or_else(|| number.map(|right| right.to_string().into())).filter(|_| limits.is_some());
        let is_enabled = can_change && text.is_some();
        ShownNumber { declared, text, limits, is_wrong: wrong_text.is_some(), is_changed: wrong_text.is_some() || self.is_changed(&declared), is_enabled }
    }

    /// Returns what is shown for the list `declared` with the entries `choices`.
    fn choice(&self, declared: OptionsSetting, choices: &'static [OptionsChoice], is_allowed: bool) -> ShownChoice {
        let value = declared.setting().and_then(|name| self.value(name));
        let chosen = value.as_ref().and_then(Value::as_str).and_then(|value| choices.iter().find(|choice| choice.value == value)).copied();
        let is_enabled = declared.is_implemented() && chosen.is_some() && is_allowed && self.is_dependency_on(&declared);
        ShownChoice { declared, choices, chosen, is_changed: self.is_changed(&declared), is_enabled }
    }

    /// Returns whether the setting that `declared` depends on is on; it is when there is none.
    fn is_dependency_on(&self, declared: &OptionsSetting) -> bool {
        declared.dependency().is_none_or(|name| self.switches.get(name).copied().unwrap_or_else(|| self.is_on(name) == Some(true)))
    }

    /// Returns whether OK would change the setting of `declared`.
    fn is_changed(&self, declared: &OptionsSetting) -> bool {
        declared.setting().is_some_and(|name| {
            let chosen = self.chosen.get(name);
            chosen.is_some() && chosen != SettingsRegistry::value_in_force(self.app, name).as_ref()
        })
    }

    /// Returns what is shown for the button or link labelled `label` that runs `command`.
    fn button(&self, label: &'static str, command: CommandId, is_allowed: bool) -> ShownButton {
        let is_implemented = CommandDispatcher::is_implemented(self.app, command);
        // What does nothing yet is disabled (OPTIONS-033).
        ShownButton { label, command, is_enabled: is_allowed && is_implemented && CommandDispatcher::is_enabled(self.app, command), is_implemented }
    }

    /// Returns whether the setting `name` is shown as on.
    fn is_on(&self, name: &str) -> Option<bool> {
        self.value(name)?.as_bool()
    }

    /// Returns the value of the setting `name` that is shown: what the user has chosen, or else what is in force (OPTIONS-043).
    fn value(&self, name: &str) -> Option<Value> {
        self.chosen.get(name).cloned().or_else(|| SettingsRegistry::value_in_force(self.app, name))
    }
}
