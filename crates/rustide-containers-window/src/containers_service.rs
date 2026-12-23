//! The [`ContainersService`] type.

use std::{collections::BTreeSet, sync::Arc};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Subscription, WeakEntity};
use rustide_user_interface::{DockingService, ListSelection, SettingsRegistry};

use crate::{
    clean_text::{LINE_LIMIT, clean_line},
    client_run::ClientOutput,
    container_description::ContainerDescription,
    container_entry::ContainerEntry,
    container_log::read_log,
    containers_settings::{DISPLAY_STRING_FORMAT, GROUP_BY_COMPOSE_PROJECT},
    containers_window::CONTAINERS_WINDOW,
    detail_part::DetailPart,
    detail_rows::{DetailContent, DetailRows},
    detail_tab::DetailTab,
    engine_clients::EngineClients,
    engine_commands,
    error::EngineError,
    image_description::{ImageDescription, parse_layers},
    image_entry::ImageEntry,
    list_row::{ListRow, RowKind},
    list_rows::{container_rows, container_text, image_rows},
    list_tab::ListTab,
    listing::{Listing, read_listing, read_listing_with_second_values},
    operation_log::OperationLog,
    read_state::ReadState,
    read_status::ReadStatus,
    running_read::RunningRead,
    selection::Selection,
    shown_rows::{RowLook, ShownRows},
};

/// What the Containers window shows, and what it reads from the container engine for that: the two lists, the selected row of each, the details of the
/// selected container or image, and the actions that ran last. The window draws it, the commands change it, and the states give it to agents.
///
/// The client of the engine never runs on the thread of the user interface: every read and every action goes on in a thread of its own, and its answer
/// arrives here later (CONTAINERS-015).
#[derive(Debug)]
pub(crate) struct ContainersService {
    /// The list that is selected (CONTAINERS-004).
    pub(crate) list_tab: ListTab,
    /// The detail tab that is selected while the list of containers is.
    container_tab: DetailTab,
    /// The detail tab that is selected while the list of images is.
    image_tab: DetailTab,
    /// What the client listed of the containers.
    pub(crate) containers: ReadState<Arc<Listing<ContainerEntry>>>,
    /// What the client listed of the images.
    pub(crate) images: ReadState<Arc<Listing<ImageEntry>>>,
    /// The rows of the containers, as the settings name and group them.
    container_rows: ShownRows,
    /// The rows of the images.
    image_rows: ShownRows,
    /// The names of the groups of containers that are closed (CONTAINERS-025).
    closed_container_groups: BTreeSet<String>,
    /// The names of the groups of images that are closed.
    closed_image_groups: BTreeSet<String>,
    /// The selected row of the containers.
    container_selection: Option<Selection>,
    /// The selected row of the images.
    image_selection: Option<Selection>,
    /// The container or image whose details are shown: the selected row of the selected list, unless that is a group.
    pub(crate) subject: Option<Selection>,
    /// The description of the subject.
    description: ReadState<DetailContent>,
    /// The log of the subject, a container.
    log: ReadState<DetailContent>,
    /// The layers of the subject, an image.
    layers: ReadState<DetailContent>,
    /// Whether Clear emptied the log that is shown (CONTAINERS-081).
    is_log_cleared: bool,
    /// Whether the details are read again when the list that is being read after an action has arrived.
    are_details_stale: bool,
    /// The selection of the table of the detail tab, which is always empty: its rows cannot be acted on (CONTAINERS-046).
    detail_selection: ListSelection<DetailRows>,
    /// The actions that ran last (CONTAINERS-070).
    pub(crate) operations: OperationLog,
    /// What waits for the end of the action that runs. Dropping it does not end the client (CONTAINERS-118).
    pub(crate) action_task: Option<gpui::Task<()>>,
    /// Whether the window was shown, so that the first list was asked for (CONTAINERS-012).
    was_shown: bool,
    /// The subscriptions to the tool windows, the settings and the end of the application.
    _subscriptions: Vec<Subscription>,
}

impl ContainersService {
    /// Creates the service, which reads nothing until the window is shown in `docking`.
    pub(crate) fn new(docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe(docking, |this, docking, context| this.follow_docking(&docking, context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
            // Nobody waits for a read when Rustide exits, so the clients of reads are ended, here and now: nothing that is left for later happens
            // any more (CONTAINERS-118). An action goes on.
            context.on_app_quit(|this, _| {
                this.containers.forget();
                this.images.forget();
                this.forget_details();
                async {}
            }),
        ];
        Self {
            list_tab: ListTab::Containers,
            container_tab: DetailTab::Environment,
            image_tab: DetailTab::Labels,
            containers: ReadState::default(),
            images: ReadState::default(),
            container_rows: ShownRows::default(),
            image_rows: ShownRows::default(),
            closed_container_groups: BTreeSet::new(),
            closed_image_groups: BTreeSet::new(),
            container_selection: None,
            image_selection: None,
            subject: None,
            description: ReadState::default(),
            log: ReadState::default(),
            layers: ReadState::default(),
            is_log_cleared: false,
            are_details_stale: false,
            detail_selection: ListSelection::default(),
            operations: OperationLog::default(),
            action_task: None,
            was_shown: false,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the detail tab that is selected for the selected list.
    pub(crate) const fn detail_tab(&self) -> DetailTab {
        match self.list_tab {
            ListTab::Containers => self.container_tab,
            ListTab::Images => self.image_tab,
        }
    }

    /// Returns how far the reading of the list `tab` is.
    pub(crate) const fn list_status(&self, tab: ListTab) -> ReadStatus {
        match tab {
            ListTab::Containers => self.containers.status,
            ListTab::Images => self.images.status,
        }
    }

    /// Returns how far the list `tab` is for whoever waits for its rows: it is being read, too, while its rows are made anew (CONTAINERS-121).
    pub(crate) const fn rows_status(&self, tab: ListTab) -> ReadStatus {
        let shown = match tab {
            ListTab::Containers => &self.container_rows,
            ListTab::Images => &self.image_rows,
        };
        if shown.making.is_some() { ReadStatus::Reading } else { self.list_status(tab) }
    }

    /// Returns whether the list `tab` is shown: it was read, and no later read failed.
    pub(crate) const fn has_list(&self, tab: ListTab) -> bool {
        match tab {
            ListTab::Containers => self.containers.value.is_some(),
            ListTab::Images => self.images.value.is_some(),
        }
    }

    /// Returns why the selected list could not be read, if it could not.
    pub(crate) const fn list_error(&self) -> Option<&EngineError> {
        match self.list_tab {
            ListTab::Containers => self.containers.error.as_ref(),
            ListTab::Images => self.images.error.as_ref(),
        }
    }

    /// Returns whether the client listed more rows for the selected list than Rustide shows (CONTAINERS-114).
    pub(crate) fn has_more_rows(&self) -> bool {
        match self.list_tab {
            ListTab::Containers => self.containers.value.as_ref().is_some_and(|listing| listing.has_more),
            ListTab::Images => self.images.value.as_ref().is_some_and(|listing| listing.has_more),
        }
    }

    /// Returns the rows of the selected list, top down.
    pub(crate) fn rows(&self) -> &[ListRow] {
        match self.list_tab {
            ListTab::Containers => &self.container_rows.rows,
            ListTab::Images => &self.image_rows.rows,
        }
    }

    /// Returns the selected row of the selected list.
    pub(crate) const fn selection(&self) -> Option<&Selection> {
        match self.list_tab {
            ListTab::Containers => self.container_selection.as_ref(),
            ListTab::Images => self.image_selection.as_ref(),
        }
    }

    /// Returns the containers that were listed last.
    pub(crate) fn container_entries(&self) -> &[ContainerEntry] {
        self.containers.value.as_ref().map_or(&[], |listing| listing.entries.as_slice())
    }

    /// Returns the images that were listed last.
    pub(crate) fn image_entries(&self) -> &[ImageEntry] {
        self.images.value.as_ref().map_or(&[], |listing| listing.entries.as_slice())
    }

    /// Returns the container that the row `row` stands for.
    pub(crate) fn container_of(&self, row: &ListRow) -> Option<&ContainerEntry> {
        match row.kind {
            RowKind::Container(position) => self.container_entries().get(position),
            RowKind::Group | RowKind::Image(_) => None,
        }
    }

    /// Returns the image that the row `row` stands for.
    pub(crate) fn image_of(&self, row: &ListRow) -> Option<&ImageEntry> {
        match row.kind {
            RowKind::Image(position) => self.image_entries().get(position),
            RowKind::Group | RowKind::Container(_) => None,
        }
    }

    /// Returns the position of the selected row among the rows of the selected list, or `None` while nothing is selected or the row is in a closed group.
    pub(crate) fn selected_row(&self) -> Option<usize> {
        let selection = self.selection()?;
        match selection {
            Selection::Group(name) => self.rows().iter().position(|row| row.kind == RowKind::Group && row.text == *name),
            Selection::Container { .. } | Selection::Image { .. } => {
                let selected = self.entry_selected_by(selection)?;
                self.rows().iter().position(|row| row.kind == selected)
            }
        }
    }

    /// Returns the container or the image that `selection` stands for, as the kind of its row, or `None` for a group and for what is not listed any more. Of
    /// entries that look the same, it is the one at the place that `selection` says (CONTAINERS-034).
    fn entry_selected_by(&self, selection: &Selection) -> Option<RowKind> {
        match selection {
            Selection::Group(_) => None,
            Selection::Container { id, twins_before } => {
                let mut twins = self.container_entries().iter().enumerate().filter(|(_, entry)| entry.id == *id);
                twins.nth(*twins_before).map(|(position, _)| RowKind::Container(position))
            }
            Selection::Image { id, reference, twins_before } => {
                let mut twins = self.image_entries().iter().enumerate().filter(|(_, entry)| entry.id == *id && entry.reference == *reference);
                twins.nth(*twins_before).map(|(position, _)| RowKind::Image(position))
            }
        }
    }

    /// Returns the container that `selection` stands for, if it stands for one that is listed.
    pub(crate) fn container_selected_by(&self, selection: &Selection) -> Option<&ContainerEntry> {
        match self.entry_selected_by(selection)? {
            RowKind::Container(position) => self.container_entries().get(position),
            RowKind::Group | RowKind::Image(_) => None,
        }
    }

    /// Returns the image that `selection` stands for, if it stands for one that is listed.
    fn image_selected_by(&self, selection: &Selection) -> Option<&ImageEntry> {
        match self.entry_selected_by(selection)? {
            RowKind::Image(position) => self.image_entries().get(position),
            RowKind::Group | RowKind::Container(_) => None,
        }
    }

    /// Returns the selected container, while the list of containers is selected and a container is selected in it.
    pub(crate) fn selected_container(&self) -> Option<&ContainerEntry> {
        self.selection().and_then(|selection| self.container_selected_by(selection))
    }

    /// Returns the selected image, while the list of images is selected and an image is selected in it.
    pub(crate) fn selected_image(&self) -> Option<&ImageEntry> {
        self.selection().and_then(|selection| self.image_selected_by(selection))
    }

    /// Returns the identifier of the row for the container or image `kind`, which no other row of its list has (CONTAINERS-104), or `None` for a group.
    pub(crate) fn row_id(&self, kind: RowKind) -> Option<String> {
        match kind {
            RowKind::Group => None,
            RowKind::Container(position) => self.containers.value.as_ref()?.row_id(position),
            RowKind::Image(position) => self.images.value.as_ref()?.row_id(position),
        }
    }

    /// Returns what [`Self::row_id`] does, but only for a row whose identifier another row of the list has too (CONTAINERS-121).
    pub(crate) fn needed_row_id(&self, kind: RowKind) -> Option<String> {
        match kind {
            RowKind::Group => None,
            RowKind::Container(position) => self.containers.value.as_ref()?.needed_row_id(position),
            RowKind::Image(position) => self.images.value.as_ref()?.needed_row_id(position),
        }
    }

    /// Returns what [`Self::needed_row_id`] does for the selected row.
    pub(crate) fn needed_row_id_of_selection(&self) -> Option<String> {
        self.selection().and_then(|selection| self.entry_selected_by(selection)).and_then(|kind| self.needed_row_id(kind))
    }

    /// Returns the container that `argument` names by its identifier or its name, or the selected one without an argument (CONTAINERS-104).
    ///
    /// # Errors
    ///
    /// Returns why there is no such container: none or more than one fits the argument, or none is selected.
    pub(crate) fn container_for(&self, argument: Option<&str>) -> Result<&ContainerEntry, String> {
        let Some(argument) = argument else { return self.selected_container().ok_or_else(|| "No container is selected.".to_owned()) };
        self.container_named(argument).map(|(_, entry)| entry)
    }

    /// Returns the container that `argument` names by its identifier or its name, and its position in the list.
    ///
    /// # Errors
    ///
    /// Returns why there is no such container: none or more than one fits the argument.
    fn container_named(&self, argument: &str) -> Result<(usize, &ContainerEntry), String> {
        let fits = |entry: &ContainerEntry| entry.id == argument || (!entry.name.is_empty() && entry.name == argument);
        let mut fitting = self.container_entries().iter().enumerate().filter(|(_, entry)| fits(entry));
        match (fitting.next(), fitting.next()) {
            (Some(found), None) => Ok(found),
            (Some(_), Some(_)) => Err(format!("More than one container in the list fits {}. Name it by its identifier.", shown_argument(argument))),
            (None, _) => Err(format!("No container in the list has the identifier or the name {}.", shown_argument(argument))),
        }
    }

    /// Returns the image that `argument` names by its identifier or its whole name, or the selected one without an argument (CONTAINERS-104).
    ///
    /// # Errors
    ///
    /// Returns why there is no such image: none or more than one row fits the argument, or none is selected.
    pub(crate) fn image_for(&self, argument: Option<&str>) -> Result<&ImageEntry, String> {
        let Some(argument) = argument else { return self.selected_image().ok_or_else(|| "No image is selected.".to_owned()) };
        self.image_named(argument).map(|(_, entry)| entry)
    }

    /// Returns the image that `argument` names by its identifier or its whole name, and its position in the list.
    ///
    /// # Errors
    ///
    /// Returns why there is no such image: none or more than one row fits the argument.
    fn image_named(&self, argument: &str) -> Result<(usize, &ImageEntry), String> {
        let fits = |entry: &ImageEntry| entry.id == argument || entry.reference.as_deref() == Some(argument);
        let mut fitting = self.image_entries().iter().enumerate().filter(|(_, entry)| fits(entry));
        match (fitting.next(), fitting.next()) {
            (Some(found), None) => Ok(found),
            (Some(_), Some(_)) => Err(format!("More than one image in the list fits {}. Name it by its whole name.", shown_argument(argument))),
            (None, _) => Err(format!("No image in the list has the identifier or the name {}.", shown_argument(argument))),
        }
    }

    /// Returns the texts of the rows of the containers that pruning would remove, sorted (CONTAINERS-065).
    pub(crate) fn stopped_containers(&self, app: &App) -> Vec<String> {
        let format = SettingsRegistry::get(app, &DISPLAY_STRING_FORMAT);
        let stopped = self.container_entries().iter().filter(|entry| entry.is_stopped());
        let mut texts: Vec<String> = stopped.map(|entry| clean_line(&container_text(entry, &format), LINE_LIMIT)).collect();
        texts.sort_by_cached_key(|text| text.to_lowercase());
        texts
    }

    /// Selects the list `tab`, and reads it when that was never done. Before the window was ever shown nothing is read: showing it reads the list that is
    /// selected then (CONTAINERS-012).
    pub(crate) fn select_list_tab(&mut self, tab: ListTab, context: &mut Context<'_, Self>) {
        self.list_tab = tab;
        if self.was_shown && self.list_status(tab) == ReadStatus::NotRead {
            self.read_list(tab, context);
        }
        self.follow_selection(context);
        context.notify();
    }

    /// Selects the detail tab `tab`, and reads what it shows when that is not there yet (CONTAINERS-013).
    ///
    /// # Errors
    ///
    /// Returns a sentence when the selected list has no such tab (CONTAINERS-120).
    pub(crate) fn select_detail_tab(&mut self, tab: DetailTab, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !DetailTab::of(self.list_tab).contains(&tab) {
            return Err(format!("The details of {} have no tab {}.", self.list_tab.name(), tab.label()));
        }
        match self.list_tab {
            ListTab::Containers => self.container_tab = tab,
            ListTab::Images => self.image_tab = tab,
        }
        self.read_missing_details(context);
        context.notify();
        Ok(())
    }

    /// Reads the selected list again, and the details of what is selected (CONTAINERS-060).
    pub(crate) fn refresh(&mut self, context: &mut Context<'_, Self>) {
        self.read_list(self.list_tab, context);
        self.forget_details();
        self.read_missing_details(context);
        context.notify();
    }

    /// Selects `selection` in the list `tab`, shows that list, and reads the details of what is selected (CONTAINERS-024).
    fn select(&mut self, tab: ListTab, selection: Option<Selection>, context: &mut Context<'_, Self>) {
        match tab {
            ListTab::Containers => self.container_selection = selection,
            ListTab::Images => self.image_selection = selection,
        }
        self.select_list_tab(tab, context);
    }

    /// Selects the container whose row has the identifier `argument`, or that `argument` names by its identifier or its name (CONTAINERS-104).
    ///
    /// # Errors
    ///
    /// Returns a sentence when no container, or more than one, fits the argument.
    pub(crate) fn select_container(&mut self, argument: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let of_row = self.containers.value.as_ref().and_then(|listing| listing.position_of_row(argument));
        let position = of_row.map_or_else(|| self.container_named(argument).map(|(position, _)| position), Ok)?;
        let (before, from) = self.container_entries().split_at_checked(position).unwrap_or_default();
        let selection = from
            .first()
            .map(|entry| Selection::Container { id: entry.id.clone(), twins_before: before.iter().filter(|earlier| earlier.id == entry.id).count() });
        self.select(ListTab::Containers, selection, context);
        Ok(())
    }

    /// Selects the image whose row has the identifier `argument`, or that `argument` names by its identifier or its whole name (CONTAINERS-104).
    ///
    /// # Errors
    ///
    /// Returns a sentence when no row of an image, or more than one, fits the argument.
    pub(crate) fn select_image(&mut self, argument: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let of_row = self.images.value.as_ref().and_then(|listing| listing.position_of_row(argument));
        let position = of_row.map_or_else(|| self.image_named(argument).map(|(position, _)| position), Ok)?;
        let (before, from) = self.image_entries().split_at_checked(position).unwrap_or_default();
        let selection = from.first().map(|entry| Selection::Image {
            id: entry.id.clone(),
            reference: entry.reference.clone(),
            twins_before: before.iter().filter(|earlier| earlier.id == entry.id && earlier.reference == entry.reference).count(),
        });
        self.select(ListTab::Images, selection, context);
        Ok(())
    }

    /// Selects the group called `name` of the selected list.
    ///
    /// # Errors
    ///
    /// Returns a sentence when the list has no such group.
    pub(crate) fn select_group(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_group(name)?;
        self.select(self.list_tab, Some(Selection::Group(name.to_owned())), context);
        Ok(())
    }

    /// Closes the group called `name` of the selected list when it is open, and opens it when it is closed (CONTAINERS-025).
    ///
    /// # Errors
    ///
    /// Returns a sentence when the list has no such group.
    pub(crate) fn toggle_group(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_group(name)?;
        let closed = match self.list_tab {
            ListTab::Containers => &mut self.closed_container_groups,
            ListTab::Images => &mut self.closed_image_groups,
        };
        if !closed.remove(name) {
            closed.insert(name.to_owned());
        }
        self.make_rows(self.list_tab, context);
        context.notify();
        Ok(())
    }

    /// Closes every group of the selected list (CONTAINERS-069).
    pub(crate) fn collapse_all(&mut self, context: &mut Context<'_, Self>) {
        let names: Vec<String> = self.rows().iter().filter(|row| row.kind == RowKind::Group).map(|row| row.text.clone()).collect();
        match self.list_tab {
            ListTab::Containers => self.closed_container_groups.extend(names),
            ListTab::Images => self.closed_image_groups.extend(names),
        }
        self.make_rows(self.list_tab, context);
        context.notify();
    }

    /// Returns whether the log of a container is what the right pane shows now.
    pub(crate) fn is_log_shown(&self) -> bool {
        self.list_tab == ListTab::Containers && self.container_tab == DetailTab::Logs && matches!(self.subject, Some(Selection::Container { .. }))
    }

    /// Reads the log that is shown again (CONTAINERS-081).
    ///
    /// # Errors
    ///
    /// Returns a sentence while no log is shown.
    pub(crate) fn refresh_log(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_log_shown()?;
        self.log.forget();
        self.is_log_cleared = false;
        self.read_missing_details(context);
        context.notify();
        Ok(())
    }

    /// Empties the log that is shown, without changing the log of the container (CONTAINERS-081).
    ///
    /// # Errors
    ///
    /// Returns a sentence while no log is shown.
    pub(crate) fn clear_log(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_log_shown()?;
        self.log.show(DetailContent::Table(Arc::default()));
        self.is_log_cleared = true;
        context.notify();
        Ok(())
    }

    /// Returns the read that serves the detail tab `tab`.
    pub(crate) const fn detail_read(&self, tab: DetailTab) -> &ReadState<DetailContent> {
        match tab {
            DetailTab::Environment | DetailTab::Labels | DetailTab::Ports | DetailTab::Volumes | DetailTab::Files | DetailTab::Details => &self.description,
            DetailTab::Logs => &self.log,
            DetailTab::Layers => &self.layers,
        }
    }

    /// Returns the rows that the selected detail tab shows.
    pub(crate) fn detail_rows(&self) -> DetailRows {
        let tab = self.detail_tab();
        DetailRows::new(self.detail_read(tab).value.clone(), tab)
    }

    /// Returns what stands below the rows of the selected detail tab, when some were left out and no row says so (CONTAINERS-114).
    pub(crate) fn detail_notice(&self) -> Option<&'static str> {
        let tab = self.detail_tab();
        self.detail_read(tab).value.as_ref()?.table(tab)?.notice
    }

    /// Returns the selection of the table of the detail tab, which is always empty.
    pub(crate) const fn detail_selection(&self) -> &ListSelection<DetailRows> {
        &self.detail_selection
    }

    /// Returns what stands in place of the rows of the selected detail tab, if something does (CONTAINERS-016, CONTAINERS-024).
    pub(crate) fn detail_message(&self) -> Option<String> {
        if self.subject.is_none() {
            return Some(format!("Select {} to see its details.", if self.list_tab == ListTab::Containers { "a container" } else { "an image" }));
        }
        let tab = self.detail_tab();
        let read = self.detail_read(tab);
        match read.status {
            ReadStatus::NotRead => None,
            ReadStatus::Reading => read.value.is_none().then(|| READING_TEXT.to_owned()),
            ReadStatus::Failed => read.error.as_ref().map(ToString::to_string),
            ReadStatus::Read => {
                let is_empty = DetailRows::new(read.value.clone(), tab).table().is_none_or(|table| table.rows.is_empty());
                (is_empty && !(tab == DetailTab::Logs && self.is_log_cleared)).then(|| tab.empty_text().to_owned())
            }
        }
    }

    /// Returns what stands in place of the rows of the selected list, if something does (CONTAINERS-016).
    pub(crate) fn list_message(&self) -> Option<String> {
        let tab = self.list_tab;
        match self.list_status(tab) {
            ReadStatus::NotRead => None,
            ReadStatus::Reading => (!self.has_list(tab)).then(|| READING_TEXT.to_owned()),
            ReadStatus::Failed => self.list_error().map(ToString::to_string),
            ReadStatus::Read => self.rows().is_empty().then(|| format!("There are no {}.", tab.name())),
        }
    }

    /// Reads the list `tab` from the engine. A read of it that runs is given up, and its client ended (CONTAINERS-014).
    pub(crate) fn read_list(&mut self, tab: ListTab, context: &mut Context<'_, Self>) {
        let clients = EngineClients::of(context);
        match tab {
            ListTab::Containers => {
                let request = self.containers.begin();
                let run = clients.read(engine_commands::list_containers());
                let mut running =
                    RunningRead::start("container list", run, true, |output| read_listing_with_second_values(&output.output, ContainerEntry::from_line));
                let guard = running.take_guard();
                let task = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                    let answer = running.answer().await.map(Arc::new);
                    Self::take_list(&service, tab, answer, rows_of_containers, |this, taken| this.containers.finish(request, taken), task_context).await;
                });
                self.containers.wait_with(task, guard);
            }
            ListTab::Images => {
                let request = self.images.begin();
                let run = clients.read(engine_commands::list_images());
                let mut running = RunningRead::start("image list", run, true, |output| read_listing(&output.output, ImageEntry::from_json));
                let guard = running.take_guard();
                let task = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                    let answer = running.answer().await.map(Arc::new);
                    Self::take_list(&service, tab, answer, rows_of_images, |this, taken| this.images.finish(request, taken), task_context).await;
                });
                self.images.wait_with(task, guard);
            }
        }
        context.notify();
    }

    /// Notes that the details are to be read again once the list `tab`, which is being read after an action, has arrived.
    pub(crate) fn expect_changed_details(&mut self, tab: ListTab) {
        self.are_details_stale = tab == self.list_tab;
    }

    /// Takes `answer`, that of a read of the list `tab`: `make` makes the rows of what was listed in the background, and `finish` hands the answer to the
    /// read, which says whether it is the one that is waited for. The list and its rows show together, so that no row stands for an entry of another list.
    /// When a group was opened or closed or a setting changed while the rows were made, they are made again.
    async fn take_list<Entry: Send + Sync + 'static>(
        service: &WeakEntity<Self>,
        tab: ListTab,
        answer: Result<Arc<Listing<Entry>>, EngineError>,
        make: RowMaker<Entry>,
        finish: impl Fn(&mut Self, Result<Arc<Listing<Entry>>, EngineError>) -> bool,
        task_context: &mut AsyncApp,
    ) {
        loop {
            let Ok(look) = service.read_with(task_context, |this, app| this.current_look(tab, app)) else { break };
            let rows = match &answer {
                Ok(listing) => {
                    let (listing, making_look) = (Arc::clone(listing), look.clone());
                    task_context.background_spawn(async move { make(&listing.entries, &making_look) }).await
                }
                Err(_) => Vec::new(),
            };
            let is_taken = service.update(task_context, |this, context| {
                let is_current = this.current_look(tab, context) == look;
                if is_current && finish(this, answer.clone()) {
                    *this.shown_rows(tab) = ShownRows { rows, look, making: None };
                    this.follow_list(tab, context);
                }
                is_current
            });
            match is_taken {
                Ok(true) => return,
                Ok(false) => {}
                Err(_) => break,
            }
        }
        tracing::debug!("a list was read after the window was gone");
    }

    /// Lets the selection and the details follow the list `tab`, which has just been read or could not be.
    fn follow_list(&mut self, tab: ListTab, context: &mut Context<'_, Self>) {
        self.drop_missing_selection(tab);
        if self.are_details_stale && tab == self.list_tab {
            self.are_details_stale = false;
            self.forget_details();
        }
        self.follow_selection(context);
        context.notify();
    }

    /// Selects nothing in the list `tab` when what is selected in it is not there any more.
    fn drop_missing_selection(&mut self, tab: ListTab) {
        let (selection, rows) = match tab {
            ListTab::Containers => (self.container_selection.as_ref(), &self.container_rows.rows),
            ListTab::Images => (self.image_selection.as_ref(), &self.image_rows.rows),
        };
        let is_there = selection.is_none_or(|selected| match selected {
            Selection::Group(name) => rows.iter().any(|row| row.kind == RowKind::Group && row.text == *name),
            Selection::Container { .. } | Selection::Image { .. } => self.entry_selected_by(selected).is_some(),
        });
        if !is_there {
            match tab {
                ListTab::Containers => self.container_selection = None,
                ListTab::Images => self.image_selection = None,
            }
        }
    }

    /// Returns the rows of the list `tab`, to change them.
    const fn shown_rows(&mut self, tab: ListTab) -> &mut ShownRows {
        match tab {
            ListTab::Containers => &mut self.container_rows,
            ListTab::Images => &mut self.image_rows,
        }
    }

    /// Returns the look that the rows of the list `tab` should have now: which groups are closed, and what the settings say.
    fn current_look(&self, tab: ListTab, app: &App) -> RowLook {
        match tab {
            ListTab::Containers => RowLook {
                closed: self.closed_container_groups.clone(),
                is_grouped: SettingsRegistry::get(app, &GROUP_BY_COMPOSE_PROJECT),
                format: clean_line(&SettingsRegistry::get(app, &DISPLAY_STRING_FORMAT), LINE_LIMIT),
            },
            ListTab::Images => RowLook { closed: self.closed_image_groups.clone(), ..RowLook::default() },
        }
    }

    /// Makes the rows of the list `tab` anew in the background from what was read last, when they should look different now (CONTAINERS-092). The rows that
    /// are there stay until then. Rows that are being made for an earlier look are given up. A selected group that is gone then is not selected any more.
    fn make_rows(&mut self, tab: ListTab, context: &mut Context<'_, Self>) {
        let look = self.current_look(tab, context);
        if self.shown_rows(tab).look == look {
            return;
        }
        let making_look = look.clone();
        let made = match tab {
            ListTab::Containers => {
                let Some(listing) = self.containers.value.clone() else { return };
                context.background_spawn(async move { rows_of_containers(&listing.entries, &making_look) })
            }
            ListTab::Images => {
                let Some(listing) = self.images.value.clone() else { return };
                context.background_spawn(async move { rows_of_images(&listing.entries, &making_look) })
            }
        };
        let making = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let rows = made.await;
            let shown = service.update(task_context, |this, update_context| {
                let made_rows = this.shown_rows(tab);
                made_rows.rows = rows;
                // This is the task that made them, so it is let go of and not dropped, which would give it up.
                if let Some(making) = made_rows.making.take() {
                    making.detach();
                }
                this.drop_missing_selection(tab);
                this.follow_selection(update_context);
                update_context.notify();
            });
            if shown.is_err() {
                tracing::debug!("the rows of a list were made after the window was gone");
            }
        });
        let shown = self.shown_rows(tab);
        shown.look = look;
        shown.making = Some(making);
    }

    /// Makes the details those of the selected row of the selected list, and reads what the selected tab shows of them when that is not there
    /// (CONTAINERS-013). The details of another row are given up, and their clients ended.
    fn follow_selection(&mut self, context: &mut Context<'_, Self>) {
        let subject = self.selection().filter(|selection| !matches!(selection, Selection::Group(_))).cloned();
        if subject != self.subject {
            self.subject = subject;
            self.forget_details();
        }
        self.read_missing_details(context);
    }

    /// Forgets what was read of the subject and gives up the reads of it that run.
    fn forget_details(&mut self) {
        self.description.forget();
        self.log.forget();
        self.layers.forget();
        self.is_log_cleared = false;
    }

    /// Reads what the selected detail tab shows of the subject, unless it is there or is being read.
    fn read_missing_details(&mut self, context: &mut Context<'_, Self>) {
        let Some(subject) = self.subject.clone() else { return };
        let tab = self.detail_tab();
        if self.detail_read(tab).status != ReadStatus::NotRead {
            return;
        }
        let part = match tab {
            DetailTab::Environment | DetailTab::Labels | DetailTab::Ports | DetailTab::Volumes | DetailTab::Details => DetailPart::Description,
            DetailTab::Logs => DetailPart::Log,
            DetailTab::Layers => DetailPart::Layers,
            DetailTab::Files => return,
        };
        let clients = EngineClients::of(context);
        let mut running = match self.detail_run(&subject, part) {
            Ok((arguments, read)) => {
                let run = if part == DetailPart::Log { clients.log(arguments) } else { clients.read(arguments) };
                RunningRead::start("container details", run, true, move |output| read(&output))
            }
            // Nothing that the engine printed becomes an argument unless it is checked, so no program is started (CONTAINERS-105).
            Err(error) => RunningRead::failed(error),
        };
        let state = match part {
            DetailPart::Description => &mut self.description,
            DetailPart::Log => &mut self.log,
            DetailPart::Layers => &mut self.layers,
        };
        let request = state.begin();
        let guard = running.take_guard();
        let task = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let answer = running.answer().await;
            if service.update(task_context, |this, update_context| this.take_details(part, request, &subject, answer, update_context)).is_err() {
                tracing::debug!("details were read after the window was gone");
            }
        });
        state.wait_with(task, guard);
        context.notify();
    }

    /// Returns the arguments that read `part` of `subject`, and what makes the content of the client's answer.
    fn detail_run(&self, subject: &Selection, part: DetailPart) -> Result<(Vec<String>, DetailReader), EngineError> {
        match subject {
            Selection::Container { .. } => {
                let entry = self.container_selected_by(subject).ok_or(EngineError::RefusedName)?;
                let passable = entry.passable_id.as_deref().ok_or(EngineError::RefusedName)?;
                match part {
                    DetailPart::Description => Ok((engine_commands::describe_container(passable)?, read_container)),
                    DetailPart::Log => Ok((engine_commands::container_log(passable)?, read_container_log)),
                    DetailPart::Layers => Err(EngineError::NotUnderstood),
                }
            }
            Selection::Image { .. } => {
                let passable = self.image_selected_by(subject).and_then(|entry| entry.passable_name.as_deref()).ok_or(EngineError::RefusedName)?;
                match part {
                    DetailPart::Description => Ok((engine_commands::describe_image(passable)?, read_image)),
                    DetailPart::Layers => Ok((engine_commands::image_history(passable)?, read_layers)),
                    DetailPart::Log => Err(EngineError::NotUnderstood),
                }
            }
            Selection::Group(_) => Err(EngineError::NotUnderstood),
        }
    }

    /// Takes the answer of the read `request` of `part`, which was asked for `subject`. It is dropped unless `subject` is still the one whose details are
    /// shown: an answer is matched by what it was asked for, never by what it says about itself (CONTAINERS-119).
    fn take_details(
        &mut self,
        part: DetailPart,
        request: u64,
        subject: &Selection,
        answer: Result<DetailContent, EngineError>,
        context: &mut Context<'_, Self>,
    ) {
        if self.subject.as_ref() != Some(subject) {
            return;
        }
        let state = match part {
            DetailPart::Description => &mut self.description,
            DetailPart::Log => &mut self.log,
            DetailPart::Layers => &mut self.layers,
        };
        if state.finish(request, answer) {
            context.notify();
        }
    }

    /// Reads the selected list when the window is shown for the first time (CONTAINERS-012).
    fn follow_docking(&mut self, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) {
        if self.was_shown || !docking.read(context).is_shown(CONTAINERS_WINDOW) {
            return;
        }
        self.was_shown = true;
        if self.list_status(self.list_tab) == ReadStatus::NotRead {
            self.read_list(self.list_tab, context);
        }
    }

    /// Names and groups the containers anew when a setting that they follow has changed, without asking the engine (CONTAINERS-092).
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        self.make_rows(ListTab::Containers, context);
    }

    /// Checks that the selected list has a group called `name`.
    fn check_group(&self, name: &str) -> Result<(), String> {
        let has_group = self.rows().iter().any(|row| row.kind == RowKind::Group && row.text == name);
        if has_group { Ok(()) } else { Err(format!("The list of {} has no group called {}.", self.list_tab.name(), shown_argument(name))) }
    }

    /// Checks that the log of a container is shown.
    fn check_log_shown(&self) -> Result<(), String> {
        if self.is_log_shown() { Ok(()) } else { Err("No log is shown. Select a container and its tab Logs first.".to_owned()) }
    }
}

/// What the window says while something is read for the first time (CONTAINERS-016).
const READING_TEXT: &str = "Reading from the container engine...";

/// Makes the rows of a list of what the client listed, for a look.
type RowMaker<Entry> = fn(&[Entry], &RowLook) -> Vec<ListRow>;

/// Returns the rows of the containers `entries` that look as `look` says.
fn rows_of_containers(entries: &[ContainerEntry], look: &RowLook) -> Vec<ListRow> {
    container_rows(entries, &look.closed, look.is_grouped, &look.format)
}

/// Returns the rows of the images `entries` that look as `look` says.
fn rows_of_images(entries: &[ImageEntry], look: &RowLook) -> Vec<ListRow> {
    image_rows(entries, &look.closed)
}

/// Makes the content of a detail tab of what the client printed.
type DetailReader = fn(&ClientOutput) -> Result<DetailContent, EngineError>;

/// Returns the description of a container that the client printed as `output`.
fn read_container(output: &ClientOutput) -> Result<DetailContent, EngineError> {
    ContainerDescription::parse(&output.output).map(|description| DetailContent::Container(Arc::new(description)))
}

/// Returns the log of a container that the client printed as `output`.
#[expect(clippy::unnecessary_wraps, reason = "every reader of what the client printed can fail, and this one is used as one of them")]
fn read_container_log(output: &ClientOutput) -> Result<DetailContent, EngineError> {
    Ok(DetailContent::Table(Arc::new(read_log(&output.output, &output.error_output, output.was_cut))))
}

/// Returns the description of an image that the client printed as `output`.
fn read_image(output: &ClientOutput) -> Result<DetailContent, EngineError> {
    ImageDescription::parse(&output.output).map(|description| DetailContent::Image(Arc::new(description)))
}

/// Returns the layers of an image that the client printed as `output`.
fn read_layers(output: &ClientOutput) -> Result<DetailContent, EngineError> {
    parse_layers(&output.output).map(|layers| DetailContent::Table(Arc::new(layers)))
}

/// Returns `argument`, what a command was given to name a row, as an error shows it: cleaned and on one line.
fn shown_argument(argument: &str) -> String {
    clean_line(argument, LINE_LIMIT)
}
