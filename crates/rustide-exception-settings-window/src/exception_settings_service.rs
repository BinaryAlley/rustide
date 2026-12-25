//! The [`ExceptionSettingsService`] type.

use std::{iter, mem};

use gpui::{Context, Subscription};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CheckState, CommandDispatcher, DebugService, ListRows as _, ListSelection, SelectionChange, SettingsRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    exception_choices::{EXCEPTIONS_SETTING, ExceptionChoice, ExceptionChoices},
    exception_group::{ExceptionGroup, GROUPS, RUNTIME_GROUP},
    exception_rows::{ExceptionRowKey, ExceptionRows, RowFilter, TypeNumbers},
    exception_target::{ExceptionTarget, OTHER_TYPES},
    listed_group::{ExceptionFlags, ListedGroup},
    type_name::TypeName,
};

/// The exceptions at which programs pause, and what the window shows of them. The choices of the user belong to the settings; the service follows them, tells
/// them to the debugger, and works without a window.
#[derive(Debug)]
pub(crate) struct ExceptionSettingsService {
    /// What the user chose, as the settings had it last.
    choices: ExceptionChoices,
    /// The groups with their lists.
    groups: Vec<ListedGroup>,
    /// Which rows are shown.
    filter: RowFilter,
    /// The numbers of the types.
    numbers: TypeNumbers,
    /// The rows that are shown.
    rows: ExceptionRows,
    /// The selected row, of which there is one at most.
    selection: ListSelection<ExceptionRows>,
    /// Whether the line for the name of a new type is open (DEBUGRUN-066).
    is_name_line_open: bool,
    /// Whether the user opened it since a window drew it last, so that it gets the focus.
    wants_focus: bool,
    /// The subscription to the settings.
    _subscription: Subscription,
}

impl ExceptionSettingsService {
    /// Creates the service with what the settings have now, and tells that to the debugger.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        let mut service = Self {
            choices: SettingsRegistry::get(context, &EXCEPTIONS_SETTING),
            groups: Vec::new(),
            filter: RowFilter::default(),
            numbers: TypeNumbers::default(),
            rows: ExceptionRows::default(),
            selection: ListSelection::default(),
            is_name_line_open: false,
            wants_focus: false,
            _subscription: context.observe_global::<SettingsRegistry>(Self::follow_settings),
        };
        service.take_choices(context);
        service
    }

    /// Returns the rows that are shown.
    pub(crate) const fn rows(&self) -> &ExceptionRows {
        &self.rows
    }

    /// Returns which row is selected.
    pub(crate) const fn selection(&self) -> &ListSelection<ExceptionRows> {
        &self.selection
    }

    /// Returns the selected row, when it is shown.
    pub(crate) fn selected(&self) -> Option<ExceptionRowKey> {
        self.selection.current_selected(&self.rows)
    }

    /// Returns what the selected row stands for, when it is shown.
    pub(crate) fn selected_target(&self) -> Option<&ExceptionTarget> {
        self.rows.row_of(self.selected()?).map(|row| &row.target)
    }

    /// Returns which rows are shown.
    pub(crate) const fn filter(&self) -> &RowFilter {
        &self.filter
    }

    /// Returns whether the line for the name of a new type is open.
    pub(crate) const fn is_name_line_open(&self) -> bool {
        self.is_name_line_open
    }

    /// Returns whether the user opened that line since this was asked last.
    pub(crate) const fn take_focus_wish(&mut self) -> bool {
        mem::replace(&mut self.wants_focus, false)
    }

    /// Returns what the window says in place of rows, when nothing is left to show.
    pub(crate) fn message(&self) -> Option<&'static str> {
        match (self.rows.row_count(), self.filter.search.is_empty()) {
            (0, true) => Some("No exception is checked."),
            (0, false) => Some("No exception matches the search."),
            (_, _) => None,
        }
    }

    /// Returns what the user chose for `target`, or `None` when that is a type which is not in the list.
    pub(crate) fn flags_of(&self, target: &ExceptionTarget) -> Option<ExceptionFlags> {
        let (ExceptionTarget::Group(group) | ExceptionTarget::Others(group) | ExceptionTarget::Type(group, _)) = target;
        self.groups.iter().find(|listed| listed.group == *group)?.flags_of(target)
    }

    /// Returns the type that a command calls `name`, or the row of the types that are not in the list.
    ///
    /// # Errors
    ///
    /// Returns that `name` is not the name of a type, or that the type is not in the list.
    pub(crate) fn type_named(&self, name: &str) -> Result<ExceptionTarget, String> {
        if name == OTHER_TYPES {
            return Ok(ExceptionTarget::Others(RUNTIME_GROUP));
        }
        let type_name = TypeName::parse(name).map_err(|error| error.to_string())?;
        let target = ExceptionTarget::Type(RUNTIME_GROUP, type_name);
        let is_listed = self.flags_of(&target).is_some();
        is_listed.then_some(target).ok_or_else(|| format!("There is no exception type \"{name}\" in the list. debug.add-exception adds one."))
    }

    /// Returns the group that a command calls `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group, with the ids of those that there are.
    pub(crate) fn group_named(id: &str) -> Result<&'static ExceptionGroup, String> {
        let ids = || GROUPS.map(|group| group.id).join(", ");
        GROUPS.into_iter().find(|group| group.id == id).ok_or_else(|| format!("There is no group called \"{id}\". There are: {}.", ids()))
    }

    /// Turns `choice` on or off for `target`, as `is_on` says (DEBUGRUN-065, DEBUGRUN-067).
    pub(crate) fn choose(&mut self, target: &ExceptionTarget, choice: ExceptionChoice, is_on: bool, context: &mut Context<'_, Self>) {
        let mut choices = self.choices.clone();
        choices.choose(target, choice, is_on);
        self.set_choices(choices, context);
    }

    /// Adds the type `name` to the list and checks it. Its group is expanded and its row selected, when the search shows it (DEBUGRUN-066).
    ///
    /// # Errors
    ///
    /// Returns why it was not added: it is not the name of a type, or there are too many.
    pub(crate) fn add(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let type_name = TypeName::parse(name).map_err(|error| error.to_string())?;
        self.add_type(type_name.clone(), context)?;
        if type_name.is_generic() {
            StatusMessage::set(context, format!("The debugger cannot pause at generic types, so it will not pause at {type_name}."));
        }
        Ok(())
    }

    /// Adds the type `type_name` as [`Self::add`] does, but says nothing of it.
    ///
    /// # Errors
    ///
    /// Returns that there are too many, without naming the type.
    pub(crate) fn add_type(&mut self, type_name: TypeName, context: &mut Context<'_, Self>) -> Result<(), String> {
        let mut choices = self.choices.clone();
        choices.add(RUNTIME_GROUP, type_name.clone())?;
        self.filter.expanded.insert(RUNTIME_GROUP.id);
        self.set_choices(choices, context);
        if let Some(key) = self.rows.key_of(&ExceptionTarget::Type(RUNTIME_GROUP, type_name)) {
            self.select(key, context);
        }
        Ok(())
    }

    /// Takes `target` out of the list (DEBUGRUN-066).
    ///
    /// # Errors
    ///
    /// Returns that it is not a type.
    pub(crate) fn delete(&mut self, target: &ExceptionTarget, context: &mut Context<'_, Self>) -> Result<(), String> {
        let ExceptionTarget::Type(group, name) = target else {
            return Err("Only a type can be deleted from the list.".to_owned());
        };
        let mut choices = self.choices.clone();
        choices.delete(group, name.clone());
        if self.selected_target() == Some(target) {
            drop(self.selection.clear());
        }
        self.set_choices(choices, context);
        Ok(())
    }

    /// Puts the lists and their check boxes back as they were at first (DEBUGRUN-066).
    pub(crate) fn restore_defaults(&mut self, context: &mut Context<'_, Self>) {
        self.set_choices(ExceptionChoices::default(), context);
    }

    /// Selects the row `key` and no other.
    pub(crate) fn select(&mut self, key: ExceptionRowKey, context: &mut Context<'_, Self>) {
        drop(self.selection.select(&self.rows, key, SelectionChange::Only));
        context.notify();
    }

    /// Selects the row of `target`.
    ///
    /// # Errors
    ///
    /// Returns that the window does not show that row.
    pub(crate) fn select_target(&mut self, target: &ExceptionTarget, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows.key_of(target).ok_or_else(|| "The window does not show that row now.".to_owned())?;
        self.select(key, context);
        Ok(())
    }

    /// Expands `group` if it is collapsed, and collapses it if it is expanded.
    pub(crate) fn toggle_group(&mut self, group: &'static ExceptionGroup, context: &mut Context<'_, Self>) {
        if !self.filter.expanded.remove(group.id) {
            self.filter.expanded.insert(group.id);
        }
        self.show_rows(context);
    }

    /// Shows only the types with `text` in their names. Beginning to search expands the groups.
    pub(crate) fn search(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.filter.search.is_empty() && !text.is_empty() {
            self.expand_groups();
        }
        text.clone_into(&mut self.filter.search);
        self.show_rows(context);
    }

    /// Shows only what is checked, or everything again. The former expands the groups.
    pub(crate) fn toggle_only_enabled(&mut self, context: &mut Context<'_, Self>) {
        self.filter.shows_only_enabled = !self.filter.shows_only_enabled;
        if self.filter.shows_only_enabled {
            self.expand_groups();
        }
        self.show_rows(context);
    }

    /// Opens the line for the name of a new type, or closes it (DEBUGRUN-066).
    pub(crate) fn toggle_name_line(&mut self, context: &mut Context<'_, Self>) {
        self.is_name_line_open = !self.is_name_line_open;
        self.wants_focus = self.is_name_line_open && CommandDispatcher::origin(context) == CommandOrigin::User;
        context.notify();
    }

    /// Returns the groups and their types as state (DEBUGRUN-069).
    pub(crate) fn state(&self) -> Value {
        let entry = |name: &str, flags: ExceptionFlags, is_added: bool| json!({ "type": name, "breaks": flags.breaks, "continuesWhenUnhandled": flags.continues, "isAdded": is_added });
        let group = |listed: &ListedGroup| {
            let others = entry(OTHER_TYPES, listed.others, false);
            let types = listed.types.iter().map(|listed_type| entry(listed_type.name.as_str(), listed_type.flags, listed_type.is_added));
            let all: Vec<Value> = iter::once(others).chain(types).collect();
            let breaks = breaks_name(listed.state_of(|flags| flags.breaks));
            json!({ "group": listed.group.id, "name": listed.group.name, "breaks": breaks, "types": all })
        };
        json!({ "groups": self.groups.iter().map(group).collect::<Vec<_>>() })
    }

    /// Expands every group.
    fn expand_groups(&mut self) {
        self.filter.expanded = GROUPS.map(|group| group.id).into();
    }

    /// Keeps `choices` as what the user chose.
    fn set_choices(&mut self, choices: ExceptionChoices, context: &mut Context<'_, Self>) {
        self.choices = choices.clone();
        self.take_choices(context);
        SettingsRegistry::set(context, &EXCEPTIONS_SETTING, choices);
    }

    /// Takes what the settings have, when that has changed.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let choices = SettingsRegistry::get(context, &EXCEPTIONS_SETTING);
        if choices != self.choices {
            self.choices = choices;
            self.take_choices(context);
        }
    }

    /// Lists the groups as the user chose, and tells the debugger, which holds for a session that goes on and for every later one (DEBUGRUN-065).
    fn take_choices(&mut self, context: &mut Context<'_, Self>) {
        self.groups = GROUPS.map(|group| self.choices.listed(group)).to_vec();
        if let Some(runtime) = self.groups.iter().find(|listed| listed.group == RUNTIME_GROUP) {
            let breaks = runtime.breaks();
            DebugService::global(context).update(context, |debugger, debug_context| debugger.set_exception_breaks(breaks, debug_context));
        }
        self.show_rows(context);
    }

    /// Makes the rows anew.
    fn show_rows(&mut self, context: &mut Context<'_, Self>) {
        self.rows = ExceptionRows::of(&self.groups, &self.filter, &mut self.numbers);
        context.notify();
    }
}

/// Returns what the states call `check`.
pub(crate) const fn breaks_name(check: CheckState) -> &'static str {
    match check {
        CheckState::Checked => "all",
        CheckState::Mixed => "some",
        CheckState::Unchecked => "none",
    }
}
