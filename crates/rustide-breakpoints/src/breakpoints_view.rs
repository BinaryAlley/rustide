//! The [`BreakpointsView`] type.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    mem,
    path::Path,
};

use gpui::{App, Context, Entity, Subscription};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_user_interface::{
    BreakpointId, BreakpointService, ClosedGroups, ColumnSorting, CommandDispatcher, DebugService, FileAccess, ListRows as _, ListSelection, ListedBreakpoint,
    SelectionChange, SettingsRegistry, drop_in_background,
};
use serde_json::Value;

use crate::{
    breakpoint_column::{BreakpointColumn, COLUMNS_SETTING},
    breakpoint_commands::needed_to_switch_on,
    breakpoint_glyph::{BreakpointGlyph, GlyphState},
    breakpoint_rows::{BreakpointRow, BreakpointRowKey, BreakpointRows, GroupNumbers, RowView, ShownBreakpoint},
    label_row::{LabelCheck, LabelRow},
    open_menu::OpenMenu,
    words_form::{WordsForm, WordsOutcome, WordsPurpose},
};

/// What a command says about a row that is not there, or that the agent who runs it is not given (BREAKPOINT-076).
pub(crate) const NO_SUCH_ROW: &str = "The Breakpoints window does not show that row now.";

/// What a command says about a group that is not there, or that the agent who runs it is not given.
pub(crate) const NO_SUCH_GROUP: &str = "There is no such breakpoint group.";

/// What the commands of a dialog say while none is open.
const NO_DIALOG: &str = "No dialog for breakpoints is open.";

/// What the Breakpoints window shows of the breakpoints and what is selected there. It works without a window, and the commands act on it.
///
/// Everything that it tells or gives is for whoever is behind what happens now: an agent is given only the breakpoints that it may use, and only the groups
/// that hold such a one or none at all (BREAKPOINT-076).
#[derive(Debug)]
pub(crate) struct BreakpointsView {
    /// The breakpoints.
    service: Entity<BreakpointService>,
    /// Which rows are shown.
    view: RowView,
    /// The rows as the user sees them, from when somebody asks for them until something changes.
    rows: RefCell<Option<BreakpointRows>>,
    /// Whether a program was being debugged when the rows were let go of last.
    has_session: bool,
    /// The numbers of the groups.
    numbers: GroupNumbers,
    /// The selected rows.
    selection: ListSelection<BreakpointRows>,
    /// The menu of the toolbar that is open.
    open_menu: Option<OpenMenu>,
    /// Whether the user wants to type into the search box.
    wants_search_focus: bool,
    /// The open dialog.
    form: Option<WordsForm>,
    /// The subscriptions to the breakpoints, the debugger and the settings.
    _subscriptions: [Subscription; 3],
}

/// The selected rows, as far as they are there and are given.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SelectedRows {
    /// The breakpoints, in the order of their rows.
    pub(crate) breakpoints: Vec<BreakpointId>,
    /// The names of the groups.
    pub(crate) groups: Vec<String>,
}

/// Knows which breakpoints somebody may use, and asks once for each file.
struct UsableFiles<'service> {
    /// The breakpoints.
    service: &'service BreakpointService,
    /// What the one may use.
    access: FileAccess,
    /// The answers.
    known: HashMap<&'service Path, bool>,
}

impl SelectedRows {
    /// Returns whether no row is selected.
    pub(crate) const fn is_empty(&self) -> bool {
        self.breakpoints.is_empty() && self.groups.is_empty()
    }
}

impl<'service> UsableFiles<'service> {
    /// Creates it for whoever is behind what happens now.
    fn now(service: &'service BreakpointService, app: &App) -> Self {
        Self { service, access: FileAccess::now(app), known: HashMap::new() }
    }

    /// Returns whether `listed` may be used.
    fn has(&mut self, listed: &'service ListedBreakpoint) -> bool {
        let (service, access) = (self.service, &self.access);
        access.is_unrestricted() || *self.known.entry(&listed.breakpoint.path).or_insert_with(|| service.may_use(listed, access))
    }
}

impl BreakpointsView {
    /// Creates the view of the breakpoints of `service`.
    pub(crate) fn new(service: &Entity<BreakpointService>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let subscriptions = [
            context.observe(service, |this, observed, observer_context| {
                this.numbers.number(observed.read(observer_context).groups().names());
                this.change(observer_context);
            }),
            context.observe(&debug, |this, _, observer_context| {
                let has_session = DebugService::can_stop(observer_context);
                if has_session != this.has_session {
                    this.has_session = has_session;
                    this.change(observer_context);
                }
            }),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                let columns = BreakpointColumn::shown(&SettingsRegistry::get(observer_context, &COLUMNS_SETTING));
                if columns != this.view.columns {
                    this.view.columns = columns;
                    this.change(observer_context);
                }
            }),
        ];
        let mut numbers = GroupNumbers::default();
        numbers.number(service.read(context).groups().names());
        let columns = BreakpointColumn::shown(&SettingsRegistry::get(context, &COLUMNS_SETTING));
        Self {
            service: service.clone(),
            view: RowView { columns, ..RowView::default() },
            rows: RefCell::default(),
            has_session: DebugService::can_stop(context),
            numbers,
            selection: ListSelection::default(),
            open_menu: None,
            wants_search_focus: false,
            form: None,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the breakpoints.
    pub(crate) const fn service(&self) -> &Entity<BreakpointService> {
        &self.service
    }

    /// Returns which rows are shown.
    pub(crate) const fn view(&self) -> &RowView {
        &self.view
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<BreakpointRows> {
        &self.selection
    }

    /// Returns the menu of the toolbar that is open.
    pub(crate) const fn open_menu(&self) -> Option<OpenMenu> {
        self.open_menu
    }

    /// Returns the rows. Those of the user are kept until something changes; for an agent this looks at every breakpoint.
    pub(crate) fn rows(&self, app: &App) -> BreakpointRows {
        if !FileAccess::now(app).is_unrestricted() {
            return self.new_rows(app);
        }
        self.rows.borrow_mut().get_or_insert_with(|| self.new_rows(app)).clone()
    }

    /// Returns the rows as they are now.
    fn new_rows(&self, app: &App) -> BreakpointRows {
        let service = self.service.read(app);
        let has_session = DebugService::can_stop(app);
        let mut usable = UsableFiles::now(service, app);
        let given = service.all().iter().filter(|listed| usable.has(listed)).map(|listed| ShownBreakpoint {
            listed,
            icon: BreakpointGlyph::of(&listed.breakpoint.settings, GlyphState::of(service, listed, app)).icon(),
            hits: has_session.then(|| service.hit_count(listed.id)),
        });
        BreakpointRows::of(given.collect(), &self.groups(app), &self.view, &self.numbers)
    }

    /// Returns the names of the groups.
    pub(crate) fn groups<'app>(&self, app: &'app App) -> Vec<&'app str> {
        let service = self.service.read(app);
        let mut usable = UsableFiles::now(service, app);
        if usable.access.is_unrestricted() {
            return service.groups().names().collect();
        }
        let mut has_given: HashMap<&str, bool> = HashMap::new();
        for listed in service.all() {
            if let Some(name) = &listed.breakpoint.group {
                let is_given = usable.has(listed);
                *has_given.entry(name).or_default() |= is_given;
            }
        }
        service.groups().names().filter(|name| has_given.get(name).copied().unwrap_or(true)).collect()
    }

    /// Returns how the group is written that a command calls `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn group_named(&self, name: &str, app: &App) -> Result<String, String> {
        let written = self.service.read(app).groups().find(name);
        written.filter(|found| self.groups(app).contains(found)).map(str::to_owned).ok_or_else(|| NO_SUCH_GROUP.to_owned())
    }

    /// Returns the breakpoints in the group `name`.
    pub(crate) fn members_of(&self, name: &str, app: &App) -> Vec<BreakpointId> {
        self.given(app, |listed| listed.breakpoint.group.as_deref() == Some(name))
    }

    /// Returns which of the breakpoints `ids` are given.
    pub(crate) fn usable_of(&self, ids: &[BreakpointId], app: &App) -> Vec<BreakpointId> {
        let wanted: HashSet<BreakpointId> = ids.iter().copied().collect();
        self.given(app, |listed| wanted.contains(&listed.id))
    }

    /// Returns whether there is a breakpoint that the search leaves.
    pub(crate) fn has_found(&self, app: &App) -> bool {
        !self.rows(app).found().is_empty()
    }

    /// Returns the breakpoints that the search leaves and that are on, or those that are off.
    pub(crate) fn found_where(&self, is_enabled: bool, app: &App) -> Vec<BreakpointId> {
        self.rows(app).found().iter().filter(|(_, is_on)| *is_on == is_enabled).map(|(id, _)| *id).collect()
    }

    /// Returns the permissions that an agent needs to switch the breakpoints `ids` on (BREAKPOINT-088).
    pub(crate) fn needed_to_switch_on(&self, ids: &[BreakpointId], app: &App) -> Vec<&'static AgentPermission> {
        let service = self.service().read(app);
        needed_to_switch_on(ids.iter().filter_map(|id| service.get(*id)))
    }

    /// Returns whether one of the breakpoints that the search leaves is on.
    pub(crate) fn has_enabled(&self, app: &App) -> bool {
        self.rows(app).found().iter().any(|(_, is_on)| *is_on)
    }

    /// Returns the selected rows.
    pub(crate) fn selected(&self, app: &App) -> SelectedRows {
        if self.selection.count() == 0 {
            return SelectedRows::default();
        }
        let rows = self.rows(app);
        let mut positions: Vec<usize> = self.selection.keys().filter_map(|key| rows.position(key)).collect();
        positions.sort_unstable();
        let mut selected = SelectedRows::default();
        for (row, _) in positions.into_iter().filter_map(|position| rows.row(position)) {
            match row {
                BreakpointRow::Breakpoint { listed, .. } => selected.breakpoints.push(listed.id),
                BreakpointRow::Group { name, .. } => selected.groups.push(name.clone()),
            }
        }
        selected
    }

    /// Returns the selected breakpoints with those in the selected groups.
    pub(crate) fn selected_with_members(&self, app: &App) -> Vec<BreakpointId> {
        let selected = self.selected(app);
        if selected.groups.is_empty() {
            return selected.breakpoints;
        }
        let (ids, groups): (HashSet<BreakpointId>, HashSet<String>) = (selected.breakpoints.into_iter().collect(), selected.groups.into_iter().collect());
        self.given(app, |listed| ids.contains(&listed.id) || listed.breakpoint.group.as_ref().is_some_and(|group| groups.contains(group)))
    }

    /// Returns the breakpoint whose row was selected last, when it still is.
    pub(crate) fn current_breakpoint(&self, app: &App) -> Option<BreakpointId> {
        if self.selection.count() == 0 {
            return None;
        }
        match self.selection.current_selected(&self.rows(app))? {
            BreakpointRowKey::Breakpoint(id) => Some(id),
            BreakpointRowKey::Group(_) => None,
        }
    }

    /// Deletes the selected breakpoints, and the selected groups without those in them (BREAKPOINT-065). A group stays as long as a breakpoint is in it that is
    /// not given (BREAKPOINT-076).
    ///
    /// # Errors
    ///
    /// Returns that nothing is selected.
    pub(crate) fn delete_selected(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let selected = self.selected(context);
        if selected.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        let members: Vec<BreakpointId> = selected.groups.iter().flat_map(|name| self.members_of(name, context)).collect();
        self.select_nothing(context);
        self.service.update(context, |service, service_context| {
            service.set_group(&members, None, service_context);
            let has_member = |name: &String| service.all().iter().any(|listed| listed.breakpoint.group.as_ref() == Some(name));
            let empty: Vec<String> = selected.groups.into_iter().filter(|name| !has_member(name)).collect();
            service.remove_groups(&empty, service_context);
            service.remove(&selected.breakpoints, service_context);
        });
        Ok(())
    }

    /// Puts the breakpoints `ids` into the group that is called `name`, or into none when that is empty (BREAKPOINT-068).
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn put_into_group(&mut self, ids: &[BreakpointId], name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let group = if name.is_empty() { None } else { Some(self.group_named(name, context)?) };
        self.service.update(context, |service, service_context| service.set_group(ids, group.as_deref(), service_context));
        Ok(())
    }

    /// Selects the row `key` as `change` says.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select(&mut self, key: BreakpointRowKey, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let rows = self.rows(context);
        if rows.row_of(key).is_none() {
            return Err(NO_SUCH_ROW.to_owned());
        }
        let replaced = self.selection.select(&rows, key, change);
        drop_in_background((rows, replaced), context);
        context.notify();
        Ok(())
    }

    /// Selects every row.
    pub(crate) fn select_all(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.rows(context);
        let replaced = self.selection.select_all(&rows);
        drop_in_background((rows, replaced), context);
        context.notify();
    }

    /// Returns the key of the group that is written `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn key_of_group(&self, name: &str) -> Result<BreakpointRowKey, String> {
        self.numbers.of(name).map(BreakpointRowKey::Group).ok_or_else(|| NO_SUCH_GROUP.to_owned())
    }

    /// Closes the group that is written `name` if it is open, and opens it if it is closed. When rows go, nothing but the row of the group stays selected, so
    /// that no command acts on what cannot be seen.
    pub(crate) fn toggle_group(&mut self, name: &str, context: &mut Context<'_, Self>) {
        let Some(number) = self.numbers.of(name) else { return };
        if self.view.closed.remove(&number) {
            self.change(context);
            return;
        }
        self.view.closed.insert(number);
        let key = BreakpointRowKey::Group(number);
        let is_selected = self.selection.contains(key);
        self.select_nothing(context);
        self.change(context);
        if is_selected {
            let rows = self.rows(context);
            let replaced = self.selection.select(&rows, key, SelectionChange::Only);
            drop_in_background((rows, replaced), context);
        }
    }

    /// Returns the names of the closed groups (SOLSTATE-043).
    pub(crate) fn closed_groups(&self) -> ClosedGroups {
        ClosedGroups { names: self.numbers.names(&self.view.closed) }
    }

    /// Closes the groups that `closed` names and opens all others. One that is not there yet, because the breakpoints are still being read, is closed when it
    /// comes (SOLSTATE-043).
    pub(crate) fn put_back(&mut self, closed: &ClosedGroups, context: &mut Context<'_, Self>) {
        self.numbers.number(closed.names.iter().map(String::as_str));
        let numbers: HashSet<u32> = closed.names.iter().filter_map(|name| self.numbers.of(name)).collect();
        if numbers != self.view.closed {
            self.view.closed = numbers;
            self.select_nothing(context);
            self.change(context);
        }
    }

    /// Opens the group that is written `name`, so that what was put into it can be seen.
    pub(crate) fn open_group(&mut self, name: &str, context: &mut Context<'_, Self>) {
        if self.numbers.of(name).is_some_and(|number| self.view.closed.remove(&number)) {
            self.change(context);
        }
    }

    /// Searches for `text`. The rows are other ones then, so that none is selected any more.
    pub(crate) fn search(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.view.search != text {
            text.clone_into(&mut self.view.search);
            self.select_nothing(context);
            self.change(context);
        }
    }

    /// Asks for the search box to be typed into, when it is the user who wants that.
    pub(crate) fn focus_search(&mut self, context: &mut Context<'_, Self>) {
        self.wants_search_focus = CommandDispatcher::origin(context) == CommandOrigin::User;
        context.notify();
    }

    /// Returns whether the user has asked for that since this was asked last.
    pub(crate) const fn take_search_focus_wish(&mut self) -> bool {
        mem::replace(&mut self.wants_search_focus, false)
    }

    /// Sorts the breakpoints as `sorting` says.
    pub(crate) fn sort(&mut self, sorting: Option<ColumnSorting>, context: &mut Context<'_, Self>) {
        self.view.sorting = sorting;
        self.change(context);
    }

    /// Opens `menu`, or closes the one that is open.
    pub(crate) fn set_open_menu(&mut self, menu: Option<OpenMenu>, context: &mut Context<'_, Self>) {
        self.open_menu = menu;
        context.notify();
    }

    /// Returns every label that a breakpoint has, by name, checked as the breakpoints `ids` have it (BREAKPOINT-069).
    fn label_rows(&self, ids: &[BreakpointId], app: &App) -> Vec<LabelRow> {
        let wanted: HashSet<BreakpointId> = ids.iter().copied().collect();
        // The name in small letters, the name as it is written first, and how many of the wanted breakpoints have it.
        let mut known: BTreeMap<String, (&str, usize)> = BTreeMap::new();
        for listed in self.service.read(app).all() {
            let is_wanted = wanted.contains(&listed.id);
            for label in &listed.breakpoint.labels {
                let (_, count) = known.entry(label.to_lowercase()).or_insert((label.as_str(), 0));
                *count = count.saturating_add(usize::from(is_wanted));
            }
        }
        known.into_values().map(|(label, count)| LabelRow::new(label.to_owned(), LabelCheck::of(count, wanted.len()))).collect()
    }

    /// Returns the labels, in small letters, of the breakpoints that an agent is given, or `None` for whoever is given all (BREAKPOINT-076).
    fn labels_given(&self, app: &App) -> Option<HashSet<String>> {
        if FileAccess::now(app).is_unrestricted() {
            return None;
        }
        let service = self.service.read(app);
        let mut usable = UsableFiles::now(service, app);
        let given = service.all().iter().filter(|listed| usable.has(listed));
        Some(given.flat_map(|listed| &listed.breakpoint.labels).map(|label| label.to_lowercase()).collect())
    }

    /// Returns the open dialog as state (BREAKPOINT-075), or `None` when none is open or it is about a breakpoint that is not given.
    pub(crate) fn form_state(&self, app: &App) -> Option<Value> {
        self.form(app).map(|form| form.state(self.labels_given(app).as_ref()))
    }

    /// Puts what the box of the dialog holds into its list of labels, checked (BREAKPOINT-069).
    ///
    /// # Errors
    ///
    /// Returns that no dialog is open, or why the text is no label.
    pub(crate) fn add_dialog_label(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.form(context).ok_or(NO_DIALOG)?;
        let form = self.form.as_mut().ok_or(NO_DIALOG)?;
        form.add_label()?;
        context.notify();
        Ok(())
    }

    /// Turns the check box of `label` in the dialog around (BREAKPOINT-069).
    ///
    /// # Errors
    ///
    /// Returns that no dialog is open, or that it has no such label.
    pub(crate) fn toggle_dialog_label(&mut self, label: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.form(context).ok_or(NO_DIALOG)?;
        let given = self.labels_given(context);
        let form = self.form.as_mut().ok_or(NO_DIALOG)?;
        form.toggle_label(label, given.as_ref())?;
        context.notify();
        Ok(())
    }

    /// Returns the open dialog, unless it is about a breakpoint that is not given.
    pub(crate) fn form(&self, app: &App) -> Option<&WordsForm> {
        self.form.as_ref().filter(|form| FileAccess::now(app).is_unrestricted() || self.usable_of(form.ids(), app).len() == form.ids().len())
    }

    /// Returns whether a dialog is open, whoever asks.
    pub(crate) const fn has_form(&self) -> bool {
        self.form.is_some()
    }

    /// Keeps `form` as the open dialog, in place of the one before.
    pub(crate) fn set_form(&mut self, form: WordsForm, context: &mut Context<'_, Self>) {
        if let Some(before) = self.form.replace(form) {
            before.close(context);
        }
        context.notify();
    }

    /// Puts `text` into the box of the dialog.
    ///
    /// # Errors
    ///
    /// Returns that none is open.
    pub(crate) fn set_dialog_text(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.form(context).ok_or(NO_DIALOG)?;
        if let Some(form) = &mut self.form {
            form.set_text(text.to_owned());
        }
        context.notify();
        Ok(())
    }

    /// Does what the dialog is for, and closes it.
    ///
    /// # Errors
    ///
    /// Returns that none is open, or why its text cannot be used. The dialog stays open then.
    pub(crate) fn confirm_dialog(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.form(context).ok_or(NO_DIALOG)?;
        let (purpose, ids, outcome) = (form.purpose(), form.ids().to_vec(), form.outcome()?);
        self.close_dialog(context)?;
        match outcome {
            WordsOutcome::Group(name) => {
                let written = self.service.update(context, |service, service_context| {
                    let written = service.add_group(&name, service_context);
                    service.set_group(&ids, written.as_deref(), service_context);
                    written
                });
                if let Some(group) = written {
                    self.numbers.number([group.as_str()].into_iter());
                    self.open_group(&group, context);
                }
            }
            WordsOutcome::Labels { added, removed } => {
                self.service.update(context, |service, service_context| service.change_labels(&ids, &added, &removed, service_context));
            }
        }
        tracing::debug!(?purpose, "a dialog for breakpoints was confirmed");
        Ok(())
    }

    /// Closes the dialog without doing anything.
    ///
    /// # Errors
    ///
    /// Returns that none is open.
    pub(crate) fn close_dialog(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.form(context).ok_or(NO_DIALOG)?;
        if let Some(form) = self.form.take() {
            form.close(context);
        }
        context.notify();
        Ok(())
    }

    /// Creates the form that `purpose` needs for the breakpoints `ids`.
    pub(crate) fn new_form(&self, purpose: WordsPurpose, ids: Vec<BreakpointId>, app: &App) -> WordsForm {
        let labels = match purpose {
            WordsPurpose::NewGroup => Vec::new(),
            WordsPurpose::Labels => self.label_rows(&ids, app),
        };
        WordsForm::new(purpose, ids, labels)
    }

    /// Returns the breakpoints that are given and that `is_wanted` says yes to.
    fn given(&self, app: &App, is_wanted: impl Fn(&ListedBreakpoint) -> bool) -> Vec<BreakpointId> {
        let service = self.service.read(app);
        let mut usable = UsableFiles::now(service, app);
        service.all().iter().filter(|listed| is_wanted(listed) && usable.has(listed)).map(|listed| listed.id).collect()
    }

    /// Lets go of the rows, because something has changed that they show.
    fn change(&mut self, context: &mut Context<'_, Self>) {
        drop_in_background(self.rows.take(), context);
        context.notify();
    }

    /// Selects nothing.
    fn select_nothing(&mut self, context: &mut Context<'_, Self>) {
        let replaced = self.selection.clear();
        drop_in_background(replaced, context);
    }
}
