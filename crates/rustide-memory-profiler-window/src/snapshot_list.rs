//! The [`SnapshotList`] type.

use std::mem;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, Window, canvas, div, point, prelude::FluentBuilder as _, px, relative,
};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, KeyboardLoss, MenuPopup, MenuPopupEvent, TextField, TextFieldEvent, check_box, dialog_text_field_style, group_digits, icon,
    is_context_menu_key, to_color, to_pixels,
};
use rustide_workspace::{MemorySnapshot, MemorySnapshotId, MemorySnapshotState};

use crate::{
    allocation_commands::SHOW_ALLOCATIONS,
    command_link::command_link,
    memory_analysis::MemoryAnalysis,
    numbers::share_of,
    profiler_commands::run_later,
    scrolled_page::bring_into_view,
    size_label::sizes_label,
    snapshot_color::snapshot_color,
    snapshot_commands::{
        BEGIN_RENAME, CANCEL_RENAME, CANCEL_SNAPSHOT, CHOOSE_SNAPSHOT, DELETE_SNAPSHOT, OPEN_SNAPSHOT, RENAME_SNAPSHOT, SELECT_SNAPSHOT, TAKE_SNAPSHOT,
        WORK_OUT_RETAINED_SIZES,
    },
    snapshot_facts::{SnapshotSizes, left_out_text, problem_text, progress_text, sizes_before, standstill_text},
    snapshot_files::SAVE_SNAPSHOT,
    tile_places::tile_beside,
};

/// How wide the border of a tile is.
const TILE_BORDER: Pixels = px(1.0);

/// The snapshots on the page of a session: a tile for each, side by side in the order of time (MEMPROF-019, MEMPROF-030).
/// What it lists belongs to the [`MemoryAnalysis`].
pub(crate) struct SnapshotList {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The box in which a name is being changed, with the snapshot that has it.
    renaming: Option<NameBox>,
    /// The snapshot that was selected when the list was drawn last, to bring the tile of another one into view.
    selected: Option<MemorySnapshotId>,
    /// Where the tiles were drawn. The list itself does not scroll.
    tiles: ScrollHandle,
    /// What scrolls the page that the list is on.
    page: ScrollHandle,
    /// The open menu of a tile and the subscription to its events.
    menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the menu was asked for. It is opened at the next render, where a window is at hand.
    pending_menu: Option<Point<Pixels>>,
    /// The focus handle.
    focus_handle: FocusHandle,
    /// The subscription that draws the list again when the analysis changes.
    _observation: Subscription,
}

/// The box in which the name of a snapshot is changed.
struct NameBox {
    /// The snapshot.
    snapshot: MemorySnapshotId,
    /// The box.
    field: Entity<TextField>,
    /// Tells when the user leaves it.
    loss: KeyboardLoss,
    /// The subscription to its events.
    _subscription: Subscription,
}

/// One of the three sizes of a tile.
struct SizeLine {
    /// What it is.
    label: &'static str,
    /// The color of its mark.
    color: Hsla,
    /// The size, if it is known.
    value: Option<u64>,
    /// By how much it has changed since the snapshot before.
    change: Option<i64>,
}

impl SnapshotList {
    /// Creates the list of the snapshots of `analysis` on the page that `page` scrolls.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, page: &ScrollHandle, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        Self {
            analysis: analysis.clone(),
            renaming: None,
            selected: None,
            tiles: ScrollHandle::new(),
            page: page.clone(),
            menu: None,
            pending_menu: None,
            focus_handle: context.focus_handle(),
            _observation: observation,
        }
    }

    /// Selects the open snapshot, or else the first, when none is selected, because the list gets the keyboard (MEMPROF-049).
    pub(crate) fn select_any(&self, app: &mut App) {
        let analysis = self.analysis.read(app);
        let first = || analysis.snapshots().first().map(MemorySnapshot::id);
        if let Some(id) = analysis.opened().or_else(first).filter(|_| analysis.selected_snapshot().is_none()) {
            run_later(SELECT_SNAPSHOT, of(id), app);
        }
    }

    /// Returns the place of the selected snapshot in the list.
    fn selected_place(&self, app: &App) -> Option<usize> {
        let analysis = self.analysis.read(app);
        let selected = analysis.selected_snapshot()?;
        analysis.snapshots().iter().position(|snapshot| snapshot.id() == selected)
    }

    /// Does what the pressed key means for the tiles by the command for it (MEMPROF-049). The keys of the box for a name are its own.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let place = self.selected_place(context);
        if is_context_menu_key(keystroke) {
            let tile = place.and_then(|selected| self.tiles.bounds_for_item(selected));
            self.pending_menu = tile.map(|bounds| point(bounds.left(), bounds.bottom().min(self.page.bounds().bottom())));
            context.notify();
        } else if !keystroke.modifiers.modified() {
            let snapshots = self.analysis.read(context).snapshots();
            let last = snapshots.len().saturating_sub(1);
            let tiles: Vec<_> = (0..snapshots.len()).map_while(|tile| self.tiles.bounds_for_item(tile)).collect();
            let before = place.map_or(0, |selected| selected.saturating_sub(1));
            let behind = place.map_or(0, |selected| selected.saturating_add(1).min(last));
            let beside = |is_down: bool| place.and_then(|selected| tile_beside(&tiles, selected, is_down));
            let (command, target) = match keystroke.key.as_str() {
                "left" => (SELECT_SNAPSHOT, Some(before)),
                "right" => (SELECT_SNAPSHOT, Some(behind)),
                "up" => (SELECT_SNAPSHOT, beside(false).or(Some(before))),
                "down" => (SELECT_SNAPSHOT, beside(true).or(Some(behind))),
                "home" => (SELECT_SNAPSHOT, Some(0)),
                "end" => (SELECT_SNAPSHOT, Some(last)),
                "enter" => (OPEN_SNAPSHOT, place),
                "space" => (CHOOSE_SNAPSHOT, place),
                "delete" => (DELETE_SNAPSHOT, place),
                _ => return,
            };
            if let Some(snapshot) = target.and_then(|wanted| snapshots.get(wanted)) {
                run_later(command, of(snapshot.id()), context);
            }
        } else {
            return;
        }
        context.stop_propagation();
    }

    /// Opens the menu of the selected snapshot at `position` in the window.
    fn open_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let analysis = self.analysis.read(context);
        let Some(snapshot) = analysis.selected_snapshot().and_then(|id| analysis.snapshot(id).ok()) else { return };
        let items = tile_menu(snapshot, analysis.is_chosen(snapshot.id()));
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.menu = None;
                popup_context.notify();
            }
        });
        self.menu = Some((popup, subscription));
    }

    /// Returns the snapshot whose tile has to come into view, because another one is selected than when the list was drawn last.
    fn follow_selection(&mut self, app: &App) -> Option<MemorySnapshotId> {
        let selected = self.analysis.read(app).selected_snapshot();
        let is_other = mem::replace(&mut self.selected, selected) != selected;
        selected.filter(|_| is_other)
    }

    /// Returns an element that fills the tile around it within its border and scrolls the page until the tile is in view. Only when it is laid out is it known
    /// where the tile is.
    fn render_scrolling(&self, context: &Context<'_, Self>) -> impl IntoElement + use<> {
        let (page, list) = (self.page.clone(), context.weak_entity());
        let check = move |bounds: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if bring_into_view(&page, bounds.dilate(TILE_BORDER)) {
                app.defer(move |later_app| {
                    if list.update(later_app, |_, list_context| list_context.notify()).is_err() {
                        tracing::debug!("the list of snapshots that was drawn is gone");
                    }
                });
            }
        };
        // Without its place it would begin behind the padding of the tile and end below it.
        canvas(check, |_, (), _, _| {}).absolute().top_0().left_0().size_full()
    }

    /// Opens or closes the box for a name, as the analysis wants it (MEMPROF-031). Whoever leaves the box means what was typed, as in the Solution Explorer.
    fn follow_renaming(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let wanted = self.analysis.read(context).renaming();
        if self.renaming.as_ref().map(|open| open.snapshot) != wanted {
            self.renaming = wanted.map(|snapshot| self.name_box(snapshot, window, context));
        }
        if let Some(NameBox { snapshot, field, loss, .. }) = &mut self.renaming {
            let (left, focus) = (*snapshot, field.focus_handle(context));
            loss.follow(&focus, window, context, move |this, left_context| this.leave_name_box(left, left_context));
        }
    }

    /// Returns a box for the name of `snapshot`, which gets the focus in `window`.
    fn name_box(&self, snapshot: MemorySnapshotId, window: &mut Window, context: &mut Context<'_, Self>) -> NameBox {
        let name = self.analysis.read(context).snapshot(snapshot).map_or_default(|known| known.name().to_owned());
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| {
            let mut field = TextField::new(&name, style, field_context).keeping_focus();
            field.select_all(field_context);
            field
        });
        let focus_handle = field.focus_handle(context);
        window.focus(&focus_handle, context);
        let events = context.subscribe(&field, move |_, submitted, event: &TextFieldEvent, field_context| match event {
            TextFieldEvent::Changed => {}
            TextFieldEvent::Submitted(_) => rename(snapshot, submitted.read(field_context).text().to_owned(), field_context),
            TextFieldEvent::Cancelled => run_later(CANCEL_RENAME, CommandArguments::default(), field_context),
        });
        NameBox { snapshot, field, loss: KeyboardLoss::default(), _subscription: events }
    }

    /// Gives `snapshot` the name in its box, unless the box is closed already.
    fn leave_name_box(&self, snapshot: MemorySnapshotId, context: &mut Context<'_, Self>) {
        let Some(open) = self.renaming.as_ref().filter(|open| open.snapshot == snapshot) else { return };
        if self.analysis.read(context).renaming() == Some(snapshot) {
            rename(snapshot, open.field.read(context).text().to_owned(), context);
        }
    }

    /// Returns the tile of `snapshot`, compared with the sizes `before` it, where the largest snapshot has `largest` bytes (MEMPROF-019). That of the snapshot
    /// `shown_first` scrolls the page until it is in view.
    fn render_tile(
        &self,
        snapshot: &MemorySnapshot,
        (before, largest, shown_first): (Option<SnapshotSizes>, u64, Option<MemorySnapshotId>),
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let id = snapshot.id();
        let analysis = self.analysis.read(context);
        let is_selected = analysis.selected_snapshot() == Some(id);
        let fill = if self.focus_handle.is_focused(window) { colors.highlight_fill } else { colors.unfocused_selection_fill };
        let border = if analysis.opened() == Some(id) { colors.tool_window_tab_frame } else { colors.pane_border };
        let sizes = SnapshotSizes::of(snapshot);
        let gap = to_pixels(metrics.list_cell_inset);
        let texts = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(gap)
            .child(self.render_heading(snapshot, sizes.is_some(), theme, window, context))
            .children(sizes.map(|known| render_sizes(id, known, before, theme)))
            .children(render_progress(snapshot, theme, context));
        div()
            .debug_selector(move || format!("memory-snapshot-{}", id.get()))
            .relative()
            .flex_none()
            .w(to_pixels(metrics.memory_profiler_tile_width))
            .flex()
            .gap(gap)
            .p(gap)
            .border_1()
            .border_color(to_color(border))
            .when(is_selected, |tile| tile.bg(to_color(fill)))
            .on_mouse_down(MouseButton::Left, move |_, _, press_app| run_later(SELECT_SNAPSHOT, of(id), press_app))
            .on_mouse_down(
                MouseButton::Right,
                context.listener(move |this, event: &MouseDownEvent, _, press_context| {
                    run_later(SELECT_SNAPSHOT, of(id), press_context);
                    this.pending_menu = Some(event.position);
                    press_context.notify();
                }),
            )
            .child(texts)
            .children(sizes.map(|known| render_bar(id, known, largest, theme)))
            .children((shown_first == Some(id)).then(|| self.render_scrolling(context)))
            .into_any_element()
    }

    /// Returns the first line of the tile of `snapshot`: its box, its name and its buttons.
    fn render_heading(&self, snapshot: &MemorySnapshot, can_open: bool, theme: &Theme, window: &Window, app: &App) -> Div {
        let metrics = &theme.metrics;
        let id = snapshot.id();
        let is_chosen = self.analysis.read(app).is_chosen(id);
        let group: SharedString = format!("memory-snapshot-{}-box", id.get()).into();
        let size = (metrics.check_box_width, metrics.check_box_height);
        let selector = group.to_string();
        let choice = can_open.then(|| {
            div()
                .debug_selector(move || selector)
                .id(group.clone())
                .group(group.clone())
                .flex_none()
                .on_click(move |_, _, click_app| run_later(CHOOSE_SNAPSHOT, of(id), click_app))
                .child(check_box(is_chosen, group, size, window, app))
        });
        let name = match self.renaming.as_ref().filter(|open| open.snapshot == id) {
            Some(open) => div().flex_1().min_w_0().child(open.field.clone()),
            None if can_open => div().flex_1().min_w_0().flex().child(link(OPEN_SNAPSHOT, snapshot.name(), of(id), theme, app).font_weight(FontWeight::BOLD)),
            None => div().flex_1().min_w_0().truncate().font_weight(FontWeight::BOLD).child(snapshot.name().to_owned()),
        };
        div()
            .flex()
            .items_center()
            .gap(to_pixels(metrics.list_cell_inset))
            .children(choice)
            .child(name)
            .child(icon_button(BEGIN_RENAME, "pencil", id, window))
            .child(icon_button(DELETE_SNAPSHOT, "remove", id, window))
    }
}

/// Returns the menu of the tile of `snapshot`, whose box is checked when it `is_chosen`: what the tile offers (MEMPROF-049).
fn tile_menu(snapshot: &MemorySnapshot, is_chosen: bool) -> Vec<MenuItem> {
    let can_open = snapshot.heap().is_some();
    let id = snapshot.id().get().to_string();
    let row = |command: CommandId, label: &'static str| MenuCommandRow::new(command).with_argument("snapshot", &id).with_label(label);
    let is_missing_sizes = matches!(snapshot.state(), MemorySnapshotState::WithoutRetainedSizes { .. }) && snapshot.progress().is_none();
    let work_out = is_missing_sizes.then(|| row(WORK_OUT_RETAINED_SIZES, "Work Out Anyway"));
    let cancel = snapshot.progress().is_some().then(|| row(CANCEL_SNAPSHOT, "Cancel"));
    let rows = [
        Some(row(OPEN_SNAPSHOT, "Open").available_when(can_open)),
        Some(row(CHOOSE_SNAPSHOT, "Compare").with_check_mark(is_chosen).available_when(can_open)),
        Some(row(SHOW_ALLOCATIONS, "Allocations Until This").available_when(snapshot.session_time().is_some())),
        Some(row(BEGIN_RENAME, "Rename")),
        work_out,
        Some(row(SAVE_SNAPSHOT, "Save As...").available_when(snapshot.heap().is_some_and(|heap| heap.unknown_address_count().is_some()))),
        cancel,
        Some(row(DELETE_SNAPSHOT, "Delete")),
    ];
    rows.into_iter().flatten().map(MenuItem::CommandRow).collect()
}

/// Returns the argument that names the snapshot `id`.
fn of(id: MemorySnapshotId) -> CommandArguments {
    CommandArguments::default().with("snapshot", id.get().to_string())
}

/// Gives the snapshot `id` the name `name`, by the command for it.
fn rename(id: MemorySnapshotId, name: String, app: &mut App) {
    run_later(RENAME_SNAPSHOT, of(id).with("name", name), app);
}

/// Returns `text` as a link that runs `command` with `arguments`, which can name a snapshot.
fn link(command: CommandId, text: &str, arguments: CommandArguments, theme: &Theme, app: &App) -> gpui::Stateful<Div> {
    let ending = arguments.get("snapshot").unwrap_or_default().to_owned();
    command_link(command, &ending, text, arguments, theme, app)
}
/// Returns the button with the icon `name` that runs `command` on the snapshot `id`.
fn icon_button(command: CommandId, name: &'static str, id: MemorySnapshotId, window: &Window) -> AnyElement {
    let selector = format!("{command}-{}", id.get());
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .flex_none()
        .on_click(move |_, _, click_app| run_later(command, of(id), click_app))
        .child(icon(name, window))
        .into_any_element()
}

/// Returns the colors of the three pieces of the bar of the snapshot `id` and of their marks: objects, the rest of the heap, and the rest of the process.
fn piece_colors(id: MemorySnapshotId, theme: &Theme) -> [Hsla; 3] {
    theme.metrics.memory_profiler_tile_shades.map(|shade| to_color(snapshot_color(id, &theme.colors)).opacity(shade))
}

/// Returns the three sizes of a snapshot, each with the mark of its piece in the bar, and the number of its objects (MEMPROF-019, MEMPROF-030).
fn render_sizes(id: MemorySnapshotId, sizes: SnapshotSizes, before: Option<SnapshotSizes>, theme: &Theme) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let changes = before.map(|then| sizes.since(then));
    let [objects, heap, process] = piece_colors(id, theme);
    let lines = [
        SizeLine { label: "Process", color: process, value: sizes.process_bytes, change: changes.and_then(|known| known.process_bytes) },
        SizeLine { label: "Heap", color: heap, value: Some(sizes.heap_bytes), change: changes.map(|known| known.heap_bytes) },
        SizeLine { label: "Objects", color: objects, value: Some(sizes.object_bytes), change: changes.map(|known| known.object_bytes) },
    ];
    let gap = to_pixels(metrics.list_cell_inset);
    let texts = lines.iter().map(|line| {
        let label = line.label;
        let text = match line.value {
            Some(bytes) => sizes_label(format!("memory-snapshot-{}-{label}", id.get()), |write| format!("{label}: {}", write(bytes))).into_any_element(),
            None => div().child(format!("{label}: unknown")).into_any_element(),
        };
        let mark = div().flex_none().size(to_pixels(metrics.memory_profiler_mark_size)).bg(line.color);
        div().flex().items_center().gap(gap).child(mark).child(text).children(render_change(line.change, theme))
    });
    let open = div()
        .id(SharedString::from(format!("memory-snapshot-{}-objects", id.get())))
        .text_color(to_color(colors.link_text))
        .hover(Styled::underline)
        .on_click(move |_, _, click_app| run_later(OPEN_SNAPSHOT, of(id), click_app))
        .child(format!("{} objects", group_digits(&sizes.objects.to_string())));
    let count = div().flex().gap(gap).child(open).children(render_change(changes.map(|known| known.objects), theme));
    div().flex().flex_col().children(texts).child(count)
}

/// Returns how many bytes the whole snapshot has: those of the process, or of the heap when that is not known.
fn whole_bytes(sizes: SnapshotSizes) -> u64 {
    sizes.process_bytes.unwrap_or_default().max(sizes.heap_bytes).max(sizes.object_bytes)
}

/// Returns the upright bar of the snapshot `id`, as high as its share of the `largest` one, with a piece for each of its sizes (MEMPROF-019).
fn render_bar(id: MemorySnapshotId, sizes: SnapshotSizes, largest: u64, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let [objects, heap, process] = piece_colors(id, theme);
    let pieces = [
        (process, whole_bytes(sizes).saturating_sub(sizes.heap_bytes.max(sizes.object_bytes))),
        (heap, sizes.heap_bytes.saturating_sub(sizes.object_bytes)),
        (objects, sizes.object_bytes),
    ];
    let pieces = pieces.map(|(color, bytes)| div().flex_none().w_full().h(relative(share_of(bytes, largest))).bg(color));
    let bar = div().debug_selector(move || format!("memory-snapshot-{}-bar", id.get())).flex_none().w(to_pixels(metrics.memory_profiler_bar_width));
    bar.h(to_pixels(metrics.memory_profiler_bar_height)).flex().flex_col().justify_end().children(pieces)
}

/// Returns the lines of the tile of `snapshot` about the work on it: how far it is, what went wrong, how long the program stood still and what was left out.
fn render_progress(snapshot: &MemorySnapshot, theme: &Theme, app: &App) -> Vec<Div> {
    let id = snapshot.id();
    let dim_line = |text: String| div().text_color(to_color(theme.colors.text_secondary)).child(text);
    let progress = snapshot.progress().map(|progress| {
        let text = div().flex_1().min_w_0().child(progress_text(&progress));
        let row = div().flex().items_center().gap(to_pixels(theme.metrics.list_cell_inset));
        row.child(text).child(link(CANCEL_SNAPSHOT, "Cancel", of(id), theme, app))
    });
    let problem = problem_text(snapshot).map(|text| {
        let again = if matches!(snapshot.state(), MemorySnapshotState::Failed(_)) {
            link(TAKE_SNAPSHOT, "Try Again", CommandArguments::default(), theme, app)
        } else {
            link(WORK_OUT_RETAINED_SIZES, "Work Out Anyway", of(id), theme, app)
        };
        div().flex().flex_col().child(text).child(div().flex().child(again))
    });
    [progress, problem, standstill_text(snapshot).map(dim_line), left_out_text(snapshot).map(dim_line)].into_iter().flatten().collect()
}

/// Returns the small triangle that says whether a number has grown or shrunk by `change`, in the colors of the events with the same meaning (DIAGTOOLS-082).
fn render_change(change: Option<i64>, theme: &Theme) -> Option<Div> {
    let change = change.filter(|difference| *difference != 0)?;
    let (mark, color) = if change > 0 { ("\u{25B2}", theme.colors.change_mark_deleted) } else { ("\u{25BC}", theme.colors.change_mark_added) };
    Some(div().flex_none().text_color(to_color(color)).child(mark))
}

impl Focusable for SnapshotList {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SnapshotList {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.follow_renaming(window, context);
        let shown_first = self.follow_selection(context);
        if let Some(position) = self.pending_menu.take() {
            self.open_menu(position, window, context);
        }
        let theme = ActiveTheme::of(context);
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let analysis = self.analysis.read(context);
        let snapshots = analysis.snapshots();
        let largest = snapshots.iter().filter_map(SnapshotSizes::of).map(whole_bytes).max().unwrap_or_default();
        let tile = |(place, snapshot)| self.render_tile(snapshot, (sizes_before(snapshots, place), largest, shown_first), &theme, window, context);
        let tiles: Vec<AnyElement> = snapshots.iter().enumerate().map(tile).collect();
        let hint = analysis.line().filter(|_| tiles.is_empty()).map(|text| div().child(text));
        let list = div().id("memory-snapshots").w_full().track_scroll(&self.tiles);
        let list = list.flex().flex_wrap().content_start().gap(gap).p(gap).children(hint).children(tiles);
        div()
            .id("memory-snapshots-page")
            .track_focus(&self.focus_handle)
            .on_key_down(context.listener(Self::key_down))
            .w_full()
            .child(list)
            .children(self.menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}
