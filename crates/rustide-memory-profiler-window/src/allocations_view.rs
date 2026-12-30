//! The [`AllocationsView`] type.

use std::{ptr, time::Duration};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, MenuCommandRow, MenuItem};
use rustide_heap_snapshot::{AllocationPart, AllocationSubject};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnListPointerEvent, ListRows as _, MenuPopup, MenuPopupEvent, RowExpansion, SplitAxis,
    ToolbarButton, ToolbarItem, ViewSplit, ViewSplitLayout, ViewSplitStyle, group_digits, minutes_text, to_color, to_pixels, tool_window_toolbar,
};
use rustide_workspace::{AllocationStretch, MemorySnapshotId};

use crate::{
    allocation_answer::AllocationAnswer,
    allocation_cells::{allocation_content, estimate_text},
    allocation_commands::{
        CLOSE_ALLOCATIONS, SELECT_ALLOCATION_ROW, SHOW_ALLOCATIONS_BY, TOGGLE_ALLOCATION_BARS, TOGGLE_ALLOCATION_PART, TOGGLE_ALLOCATION_ROW,
    },
    allocation_question::{AllocationView, part_name, subject_row},
    allocation_table::AllocationTable,
    beside_allocations::{BesideAllocations, beside},
    call_bars_view::CallBarsView,
    command_link::command_link,
    dominator_view::view_split_style,
    memory_analysis::MemoryAnalysis,
    overview_view::{DrawnRing, DrawnRingRow, heading, render_drawn_ring},
    profiled_session::sentence,
    profiler_commands::run_later,
    scrolled_page::ScrolledPage,
    session_page::missing_text,
    shown_allocations::ShownAllocations,
    snapshot_commands::GO_TO_SOURCE,
};

/// What a list says while its rows are worked out.
const WORKING: &str = "The allocations are being counted...";

/// What stands beside a list in which nothing is selected.
const NOTHING_SELECTED: &str = "Select a row to see more about it.";

/// How a list and what is about its selected row divide the width, or the height in a narrow document (MEMPROF-154).
const SIDE_SPLIT: ViewSplitStyle = view_split_style("memory-profiler-allocations-splitter");

/// How a tree of calls and the types below it divide the height.
const LOWER_SPLIT: ViewSplitStyle = ViewSplitStyle { layout: ViewSplitLayout::Fixed(SplitAxis::Column), ..SIDE_SPLIT };

/// One of the two lists.
struct ListPane {
    /// Whether it is the one beside.
    is_beside: bool,
    /// The list control.
    list: Entity<ColumnList<AllocationTable>>,
    /// What gets its keys.
    focus_handle: FocusHandle,
    /// The rows that it has, with what they answer.
    listed: Option<(AllocationTable, AllocationView, AllocationPart)>,
    /// The text in place of the rows.
    message: Option<SharedString>,
}

/// The allocations of a stretch of time: the views of MEMPROF-092, each with what is about its selected row beside it. What they show belongs to the
/// [`MemoryAnalysis`], and whatever the mouse and the keys do here runs a command.
pub(crate) struct AllocationsView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The list in view and the one beside it.
    panes: [ListPane; 2],
    /// The calls as bars, which can take the place of the list in view.
    bars: Entity<CallBarsView>,
    /// The border between both, when they stand side by side and when they stand below each other.
    splits: [ViewSplit; 2],
    /// The rings and the list below them, which scroll together where both do not fit.
    ring_page: ScrolledPage,
    /// The open menu of a row and the subscription to its events.
    row_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the menu of the selected row was asked for, and whether that is in the list beside. It is opened at the next render, where a window is at hand.
    pending_menu: Option<(Point<Pixels>, bool)>,
    /// The subscriptions to the analysis and the lists.
    _subscriptions: Vec<Subscription>,
}

impl AllocationsView {
    /// Creates the view of the allocations of `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let metrics = ActiveTheme::of(context).metrics;
        let panes = [("memory-profiler-allocations", false), ("memory-profiler-allocations-beside", true)].map(|(name, is_beside)| {
            let (read, focus_handle) = (analysis.clone(), context.focus_handle());
            let list_focus = focus_handle.clone();
            let columns = allocation_content(AllocationView::Types, AllocationPart::Type, &metrics);
            let list = context.new(|_| {
                let list = ColumnList::new(name, columns, AllocationTable::none(), move |app| read.read(app).allocation_choice(is_beside), list_focus);
                list.with_fold_clicks().with_minimum_width("name", metrics.memory_profiler_name_column_minimum_width)
            });
            ListPane { is_beside, list, focus_handle, listed: None, message: None }
        });
        let mut subscriptions = vec![context.observe(analysis, |this, _, observer_context| {
            this.refresh(observer_context);
            observer_context.notify();
        })];
        for ListPane { is_beside, list, .. } in &panes {
            let is_beside = *is_beside;
            subscriptions.push(context.subscribe(list, move |this, _, event: &ColumnListEvent<u32>, list_context| {
                this.handle_list_event(*event, is_beside, list_context);
            }));
            subscriptions.push(context.subscribe(list, move |_, _, event: &ColumnListPointerEvent<u32>, list_context| {
                if let ColumnListPointerEvent::ExpanderClicked(number) = event {
                    run_later(TOGGLE_ALLOCATION_ROW, number_arguments(*number, is_beside), list_context);
                }
            }));
        }
        let share = analysis.read(context).allocations_share;
        let splits = [SIDE_SPLIT, LOWER_SPLIT].map(|style| ViewSplit::new(style, share));
        let bars = context.new(|bars_context| CallBarsView::new(analysis, bars_context));
        let (analysis, ring_page) = (analysis.clone(), ScrolledPage::default());
        Self { analysis, panes, bars, splits, ring_page, row_menu: None, pending_menu: None, _subscriptions: subscriptions }
    }

    /// Returns the list in view, or the one beside it when it `is_beside`.
    const fn pane(&self, is_beside: bool) -> &ListPane {
        let [main, beside] = &self.panes;
        if is_beside { beside } else { main }
    }

    /// Returns the focus handle of the list beside.
    pub(crate) fn beside_focus(&self) -> FocusHandle {
        self.pane(true).focus_handle.clone()
    }

    /// Gives the lists the rows that there are now, if they are others than they have.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let share = self.analysis.read(context).allocations_share;
        for split in &mut self.splits {
            split.set_share(share);
        }
        let metrics = ActiveTheme::of(context).metrics;
        for pane in &mut self.panes {
            let shown = self.analysis.read(context).allocations().filter(|shown| shown.is_open);
            let message: Option<SharedString> = shown.and_then(|known| list_message(known, pane.is_beside)).map(Into::into);
            let table = shown.and_then(|known| known.list_at(pane.is_beside)).map(|list| list.table.clone());
            let view =
                shown.map_or(AllocationView::Types, |known| known.beside.as_ref().filter(|_| pane.is_beside).map_or(known.question.view, |side| side.view));
            let kind = shown.map_or(AllocationPart::Type, |known| known.question.kind);
            let wanted = (table.unwrap_or_else(AllocationTable::none), view, kind);
            let is_empty = |known: &AllocationTable| known.row_count() == 0;
            let is_same = pane.listed.as_ref().is_some_and(|(listed, before, before_kind)| {
                (listed.is_clone_of(&wanted.0) || is_empty(listed) && is_empty(&wanted.0)) && (*before, *before_kind) == (view, kind)
            });
            if is_same && pane.message == message {
                continue;
            }
            let has_other_columns = pane.listed.as_ref().is_none_or(|(_, before, before_kind)| (*before, *before_kind) != (view, kind));
            let has_other_answer = pane.listed.as_ref().is_none_or(|(listed, ..)| !ptr::eq(listed.answer(), wanted.0.answer()));
            let rows = wanted.0.clone();
            pane.listed = Some(wanted);
            pane.message.clone_from(&message);
            pane.list.update(context, |list, list_context| {
                if has_other_columns {
                    list.set_content(allocation_content(view, kind, &metrics), ColumnListLook::Table, list_context);
                }
                list.set_rows(rows, message, list_context);
                if has_other_answer {
                    list.scroll_to_top(list_context);
                }
            });
        }
    }

    /// Reacts to the mouse and the keys in a list by running the commands that these stand for (AGENTS.md rule 22).
    fn handle_list_event(&mut self, event: ColumnListEvent<u32>, is_beside: bool, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => run_later(SELECT_ALLOCATION_ROW, number_arguments(key, is_beside), context),
            ColumnListEvent::Activated(key) => {
                run_later(SELECT_ALLOCATION_ROW, number_arguments(key, is_beside), context);
                let list = self.analysis.read(context).allocations().and_then(|shown| shown.list_at(is_beside));
                let named = list.and_then(|known| known.table.values(key)?.named);
                match (self.expansion_of(key, is_beside, context), named) {
                    (Some(RowExpansion::Collapsed | RowExpansion::Expanded), _) => {
                        run_later(TOGGLE_ALLOCATION_ROW, number_arguments(key, is_beside), context);
                    }
                    (_, Some(subject @ (AllocationSubject::Method(_) | AllocationSubject::Type(_)))) => {
                        run_later(GO_TO_SOURCE, row_arguments(subject), context);
                    }
                    (_, Some(AllocationSubject::Part(..) | AllocationSubject::Place(_)) | None) => {}
                }
            }
            ColumnListEvent::ContextMenuRequested { key: Some(key), position } => {
                run_later(SELECT_ALLOCATION_ROW, number_arguments(key, is_beside), context);
                self.pending_menu = Some((position, is_beside));
                context.notify();
            }
            // The lists are in the order of the sizes, which is what they are for, and keep the widths while they are open.
            ColumnListEvent::ContextMenuRequested { key: None, .. }
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::FilterRequested(_) => {}
        }
    }

    /// Returns whether the row `number` is open, or `None` when it is in no tree.
    fn expansion_of(&self, number: u32, is_beside: bool, app: &App) -> Option<RowExpansion> {
        let table = &self.analysis.read(app).allocations()?.list_at(is_beside)?.table;
        table.tree_place(table.position(number)?).map(|(_, expansion)| expansion)
    }

    /// Handles a key in the list in view, or in the one beside it when it `is_beside`: Left and Right close and open rows, Del takes a part out, and the
    /// others go to the list.
    fn key_down(&mut self, event: &KeyDownEvent, is_beside: bool, window: &Window, context: &mut Context<'_, Self>) {
        let pane = self.pane(is_beside);
        if !pane.focus_handle.is_focused(window) {
            return;
        }
        let list = pane.list.clone();
        let is_handled = !event.keystroke.modifiers.modified() && self.act_on_key(&event.keystroke.key, is_beside, context);
        if is_handled || list.update(context, |shown, list_context| shown.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Runs the command that `key` stands for in the selected row, and returns whether there is one.
    fn act_on_key(&self, key: &str, is_beside: bool, context: &mut Context<'_, Self>) -> bool {
        let Some(shown) = self.analysis.read(context).allocations() else { return false };
        let Some(list) = shown.list_at(is_beside) else { return false };
        let Some(number) = list.selected() else { return false };
        let expansion = self.expansion_of(number, is_beside, context);
        let subject = list.table.values(number).and_then(|values| values.subject);
        let (command, arguments) = match (key, expansion, subject) {
            ("delete", _, Some(part @ AllocationSubject::Part(..))) => (TOGGLE_ALLOCATION_PART, row_arguments(part)),
            ("right", Some(RowExpansion::Collapsed), _) | ("left", Some(RowExpansion::Expanded), _) => {
                (TOGGLE_ALLOCATION_ROW, number_arguments(number, is_beside))
            }
            ("left", Some(_), _) => {
                let Some(above) = list.table.parent_of(number) else { return false };
                (SELECT_ALLOCATION_ROW, number_arguments(above, is_beside))
            }
            _ => return false,
        };
        run_later(command, arguments, context);
        true
    }

    /// Opens the menu of the selected row at `position` in the window.
    fn open_menu(&mut self, (position, is_beside): (Point<Pixels>, bool), window: &mut Window, context: &mut Context<'_, Self>) {
        let shown = self.analysis.read(context).allocations();
        let values = shown.and_then(|known| known.list_at(is_beside)).and_then(|list| list.table.values(list.selected()?));
        let items = values.and_then(|row| row.named).zip(shown).map_or_default(|(subject, known)| row_menu(subject, known));
        if items.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.row_menu = None;
                popup_context.notify();
            }
        });
        self.row_menu = Some((popup, subscription));
    }

    /// Returns the list in view, or the one beside it when it `is_beside`, which fills its room.
    fn render_list(&self, is_beside: bool, context: &Context<'_, Self>) -> Div {
        div().flex_1().min_h_0().child(self.render_framed_list(is_beside, context))
    }

    /// Returns the list as [`Self::render_list`] has it, as high as what it is put into.
    fn render_framed_list(&self, is_beside: bool, context: &Context<'_, Self>) -> Div {
        let pane = self.pane(is_beside);
        let keys = context.listener(move |this, event: &KeyDownEvent, window, key_context| this.key_down(event, is_beside, window, key_context));
        let has_bars = !is_beside && self.analysis.read(context).allocations().is_some_and(|shown| shown.bars().is_some());
        let framed = div().track_focus(&pane.focus_handle).size_full();
        // The keys are those of the rows, and the bars have none.
        if has_bars { framed.child(self.bars.clone()) } else { framed.on_key_down(keys).child(pane.list.clone()) }
    }

    /// Returns what stands beside the list: what it is about, its rings and its list (MEMPROF-092).
    fn render_beside(&self, shown: &ShownAllocations, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let page = div().size_full().flex().flex_col();
        let Some(beside) = &shown.beside else {
            let text = shown.listed().map(|_| NOTHING_SELECTED);
            return page.child(div().p(gap).text_color(to_color(theme.colors.text_secondary)).children(text)).into_any_element();
        };
        let title = div().debug_selector(|| "memory-profiler-allocations-about".to_owned()).flex_none().p(gap).truncate();
        let page = page.child(title.child(heading(&beside_title(shown, beside))));
        if beside.rings.is_empty() {
            return page.child(self.render_list(true, context)).into_any_element();
        }
        let rings = beside.rings.iter().map(|(view, answer)| render_ring(shown, *view, answer, theme));
        let rings = div().flex_none().flex().flex_wrap().gap(gap + gap).p(gap).children(rings);
        // Where both do not fit they scroll together, so that the list keeps the height of a few rows (MEMPROF-154).
        // The height of that is only known once the rings have their place, so the list is laid over it.
        let list = self.render_framed_list(true, context).absolute().top_0().left_0();
        let list = div().relative().flex_1().min_h(to_pixels(theme.metrics.memory_profiler_list_minimum_height)).child(list);
        let body = div().min_h_full().flex().flex_col().child(rings).child(list);
        let scrolled = self.ring_page.render("memory-profiler-allocations-rings", body, |this: &mut Self| &mut this.ring_page, theme, context);
        page.child(div().flex_1().min_h_0().child(scrolled)).into_any_element()
    }
}

/// Returns what stands above the part `beside` the list.
fn beside_title(shown: &ShownAllocations, beside: &BesideAllocations) -> String {
    let what = match beside.view {
        AllocationView::Callers => "Callers",
        AllocationView::MergedCalls => "Calls",
        AllocationView::Types | AllocationView::Methods | AllocationView::Calls | AllocationView::Parts | AllocationView::Collected => "Allocated Types",
    };
    let name = beside.of.zip(shown.selection.as_ref()).map(|(subject, selection)| selection.name(subject));
    name.map_or_else(|| format!("{what} of Everything"), |known| format!("{what} of {known}"))
}

/// Returns the ring of the largest rows of `answer`, which are types or methods.
fn render_ring(shown: &ShownAllocations, view: AllocationView, answer: &AllocationAnswer, theme: &Theme) -> AnyElement {
    let (title, ending) = if view == AllocationView::Methods { ("Largest Methods", "allocating-methods") } else { ("Largest Types", "allocated-types") };
    let rows = BesideAllocations::largest(answer).iter().map(|row| {
        let name = shown.selection.as_ref().map_or_default(|selection| selection.name(row.subject).to_owned());
        let sign = if row.estimate.is_rough() { "~" } else { "" };
        DrawnRingRow { row: subject_row(row.subject), bytes: row.estimate.bytes, sign, name: div().child(div().truncate().child(name)) }
    });
    render_drawn_ring(DrawnRing { heading: title, ending, rows: rows.collect(), whole: answer.total.bytes }, theme)
}

/// Returns the text in place of the rows of the list in view, or of the one beside it when it `is_beside`.
fn list_message(shown: &ShownAllocations, is_beside: bool) -> Option<String> {
    let list = if is_beside { shown.beside.as_ref()?.list.as_ref() } else { shown.list.as_ref() };
    match list {
        None => Some(WORKING.to_owned()),
        Some(Err(problem)) => Some(problem.clone()),
        Some(Ok(known)) if known.table.row_count() == 0 && is_beside => Some("It has allocated nothing itself.".to_owned()),
        Some(Ok(known)) if known.table.row_count() == 0 => Some(shown.share_message().unwrap_or("Nothing was allocated in this time.").to_owned()),
        Some(Ok(_)) => None,
    }
}

/// Returns the menu of a row that has the name of `subject`: the same in the other views (MEMPROF-093), and for a part to take it out (MEMPROF-092).
fn row_menu(subject: AllocationSubject, shown: &ShownAllocations) -> Vec<MenuItem> {
    let row = subject_row(subject);
    let to_view = |view: AllocationView, label: &'static str| {
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_ALLOCATIONS_BY).with_argument("view", view.name()).with_argument("of", &row).with_label(label))
    };
    let calls = [(AllocationView::Calls, "Show in Call Tree"), (AllocationView::Callers, "Show Callers")];
    let views = match subject {
        AllocationSubject::Type(_) => vec![(AllocationView::Methods, "Show Allocating Methods")],
        AllocationSubject::Method(_) | AllocationSubject::Place(_) => vec![(AllocationView::Types, "Show Allocated Types")],
        AllocationSubject::Part(..) => vec![(AllocationView::Types, "Show Allocated Types"), (AllocationView::Methods, "Show Allocating Methods")],
    };
    let mut items: Vec<MenuItem> = views.into_iter().chain(calls).map(|(view, label)| to_view(view, label)).collect();
    let first = if matches!(subject, AllocationSubject::Part(..)) {
        let label = if shown.without.contains(&subject) { "Put Back" } else { "Take Out" };
        MenuCommandRow::new(TOGGLE_ALLOCATION_PART).with_argument("row", &row).with_label(label)
    } else {
        MenuCommandRow::new(GO_TO_SOURCE).with_argument("row", &row)
    };
    items.insert(0, MenuItem::CommandRow(first));
    items.insert(1, MenuItem::Separator);
    items
}

/// Returns what time `shown` is about, where `name_of` names a snapshot.
fn stretch_text(shown: &ShownAllocations, name_of: impl Fn(MemorySnapshotId) -> String) -> String {
    let time = |time: Duration| minutes_text(u64::try_from(time.as_millis()).unwrap_or(u64::MAX));
    match shown.stretch {
        AllocationStretch::Between(..) => format!("Allocations from {} to {}", time(shown.times.0), time(shown.times.1)),
        AllocationStretch::UntilSnapshot(id) => format!("Allocations until {}", name_of(id)),
        AllocationStretch::BetweenSnapshots(before, after) => format!("Allocations between {} and {}", name_of(before), name_of(after)),
    }
}

/// Returns the lines above the views: the way back, the time, the sum, and what is wrong with it (MEMPROF-090, MEMPROF-091).
fn render_heading(analysis: &MemoryAnalysis, shown: &ShownAllocations, theme: &Theme, app: &App) -> Div {
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let secondary = to_color(theme.colors.text_secondary);
    let name_of = |id: MemorySnapshotId| {
        let known = analysis.snapshots().iter().find(|snapshot| snapshot.id() == id);
        known.map_or_else(|| "a snapshot that is gone".to_owned(), |snapshot| snapshot.name().to_owned())
    };
    let title = div().flex_none().font_weight(FontWeight::BOLD).child(stretch_text(shown, name_of));
    let sum = shown.answered().map(|answer| {
        let count = group_digits(&answer.total.sample_count.to_string());
        div().debug_selector(|| "memory-profiler-allocations-sum".to_owned()).child(format!("About {}, from {count} samples", estimate_text(answer.total)))
    });
    let only = shown.question.of.zip(shown.selection.as_ref()).map(|(subject, selection)| {
        let arguments = CommandArguments::default().with("view", shown.question.view.name());
        let text = div().min_w_0().truncate().child(format!("Only of {}", selection.name(subject)));
        div().flex().gap(gap).child(text).child(command_link(SHOW_ALLOCATIONS_BY, "everything", "Show Everything", arguments, theme, app))
    });
    let cut = shown.answered().filter(|answer| answer.is_cut()).map(|_| "There are too many calls to show all of them.".to_owned());
    let status = analysis.recording();
    let missing = status.as_ref().and_then(|known| missing_text(known.lost_count));
    let limit = status.and_then(|known| known.limit).map(|limit| sentence(&limit));
    let messages = [shown.share_message().map(str::to_owned), missing, limit, cut].into_iter().flatten();
    let messages = messages.map(|text| div().debug_selector(|| "memory-profiler-allocations-message".to_owned()).text_color(secondary).child(text));
    let first = div().flex().flex_wrap().gap(gap + gap).child(title).children(sum);
    let back = div().flex().child(command_link(CLOSE_ALLOCATIONS, "link", "Back to the Session", CommandArguments::default(), theme, app));
    div().flex_none().flex().flex_col().p(gap).child(back).child(first).children(only).children(messages)
}

/// Returns the buttons with which `shown` goes to another view, and below them those for the forms of the present one (MEMPROF-092).
fn render_buttons(shown: &ShownAllocations, app: &App) -> Div {
    let present = shown.question.view;
    let button = |name: &'static str, view: AllocationView, label: &'static str, is_checked: bool| {
        view_button(name, label, CommandArguments::default().with("view", view.name()), is_checked, app)
    };
    let is_tree = matches!(present, AllocationView::Calls | AllocationView::MergedCalls | AllocationView::Callers);
    let mut views = vec![
        button("types", AllocationView::Types, "Types", present == AllocationView::Types),
        button("methods", AllocationView::Methods, "Methods", present == AllocationView::Methods),
        button("call-tree", AllocationView::Calls, "Call Tree", is_tree),
        button("parts", AllocationView::Parts, "Parts", present == AllocationView::Parts),
    ];
    if matches!(shown.stretch, AllocationStretch::BetweenSnapshots(..)) {
        views.push(button("collected", AllocationView::Collected, "Allocated and Collected", present == AllocationView::Collected));
    }
    let bars = ToolbarButton::without_icon(TOGGLE_ALLOCATION_BARS, "Bars", "Show each call as a bar that is as wide as its share.");
    let forms = if is_tree {
        let of = |arguments: CommandArguments| match shown.question.of {
            Some(subject) => arguments.with("of", subject_row(subject)),
            None => arguments,
        };
        let form =
            |name, view: AllocationView, label| view_button(name, label, of(CommandArguments::default().with("view", view.name())), present == view, app);
        vec![
            form("calls", AllocationView::Calls, "By Thread"),
            form("merged-calls", AllocationView::MergedCalls, "All Threads Together"),
            form("callers", AllocationView::Callers, "From the Allocating Method"),
            tool_window_toolbar(vec![ToolbarItem::Button(bars.checked(shown.has_bars))], app).into_any_element(),
        ]
    } else if present == AllocationView::Parts {
        let kinds = [(AllocationPart::Type, "By Type"), (AllocationPart::Namespace, "By Namespace"), (AllocationPart::Assembly, "By Assembly")];
        let of_kind = |(kind, label)| {
            let arguments = CommandArguments::default().with("view", present.name()).with("kind", part_name(kind));
            view_button(part_name(kind), label, arguments, shown.question.kind == kind, app)
        };
        kinds.map(of_kind).into()
    } else {
        Vec::new()
    };
    let forms = (!forms.is_empty()).then(|| div().flex().children(forms));
    div().flex_none().flex().flex_col().child(div().flex().children(views)).children(forms)
}

/// Returns the button called `name` with the text `label`, which asks what `arguments` say. Each has an id of its own, because all run the same command.
fn view_button(name: &'static str, label: &'static str, arguments: CommandArguments, is_checked: bool, app: &App) -> AnyElement {
    let button = ToolbarButton::without_icon(SHOW_ALLOCATIONS_BY, label, label).with_arguments(arguments).checked(is_checked);
    let id = SharedString::from(format!("memory-profiler-allocations-by-{name}"));
    let selector = id.to_string();
    div().id(id).debug_selector(move || selector).flex_none().child(tool_window_toolbar(vec![ToolbarItem::Button(button)], app)).into_any_element()
}

/// Returns the arguments that name the row `number` of one of the lists.
fn number_arguments(number: u32, is_beside: bool) -> CommandArguments {
    CommandArguments::default().with("number", number.to_string()).with("list", if is_beside { "beside" } else { "main" })
}

/// Returns the argument that names `subject`.
fn row_arguments(subject: AllocationSubject) -> CommandArguments {
    CommandArguments::default().with("row", subject_row(subject))
}

impl Focusable for AllocationsView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.pane(false).focus_handle.clone()
    }
}

impl Render for AllocationsView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.refresh(context);
        if let Some(place) = self.pending_menu.take() {
            self.open_menu(place, window, context);
        }
        let theme = ActiveTheme::of(context);
        let analysis = self.analysis.read(context);
        let Some(shown) = analysis.allocations() else { return div() };
        let (above, buttons) = (render_heading(analysis, shown, &theme, context), render_buttons(shown, context));
        let main = div().size_full().flex().flex_col().child(self.render_list(false, context)).into_any_element();
        let parts = (main, self.render_beside(shown, &theme, context));
        let [side, lower] = &self.splits;
        // The types of a call stand below the tree, whose rows need the width.
        let divided = if beside(shown.question.view).1 == AllocationView::Types {
            lower.render(parts, lower_split, &theme, context)
        } else {
            side.render(parts, side_split, &theme, context)
        };
        div()
            .debug_selector(|| "memory-profiler-allocations-page".to_owned())
            .size_full()
            .flex()
            .flex_col()
            .child(above)
            .child(buttons)
            .child(div().flex_1().min_h_0().flex().flex_col().child(divided))
            .children(self.row_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Returns the border between the list and what is at its right, or below it in a narrow document.
const fn side_split(view: &mut AllocationsView) -> &mut ViewSplit {
    let [side, _] = &mut view.splits;
    side
}

/// Returns the border between a tree and what is below it.
const fn lower_split(view: &mut AllocationsView) -> &mut ViewSplit {
    let [_, lower] = &mut view.splits;
    lower
}
