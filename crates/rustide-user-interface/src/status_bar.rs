//! The status bar at the bottom of the main window: its message, what runs, and the items at its right end (MAINWIN-033 to MAINWIN-036, MAINWIN-046 to
//! MAINWIN-048).

use gpui::{
    AnyElement, App, Div, Global, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _,
    TextOverflow, Window, div, px,
};
use rustide_commands::CommandId;
use rustide_theme::{Theme, ThemeColor, ThemeColors, ThemeMetrics};
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, DebugPhase, DebugService, StatusBarSide, StatusMessage, TooltipMemory,
    running_place::{RunningPlace, RunningRoom},
    single_line,
    single_line::CUT_OFF_MARK,
    status_bar_group::{PlacedItem, status_bar_items},
    status_bar_item::{present_fields, run_clicked},
    text_measure::text_width,
    to_color,
};

/// What the last drawing of the status bar leaves for the next one and for its state.
#[derive(Debug, Clone, Default, PartialEq)]
struct DrawnStatusBar {
    /// The keys ([`StatusBarItem::key`](crate::StatusBarItem::key)) of the items that were left out for lack of room.
    left_out: Vec<SharedString>,
    /// Where what runs stands.
    running: RunningPlace,
}

impl Global for DrawnStatusBar {}

/// What decides whether an item has room.
#[derive(Debug, Clone, Copy)]
struct ItemSize {
    /// Where the item stands.
    side: StatusBarSide,
    /// How wide it is.
    width: Pixels,
    /// How long it stays, or `None` when it always shows.
    priority: Option<u32>,
}

/// The items of the status bar as elements, each part left to right.
#[derive(Default)]
struct DrawnItems {
    /// Those of what runs, each with the identifier of its group.
    running: Vec<(&'static str, AnyElement)>,
    /// Those at the right end.
    right: Vec<AnyElement>,
    /// The keys of those that have no room.
    left_out: Vec<SharedString>,
}

/// Returns the status bar: its message, what runs, and the items of the right side at the right end.
///
/// Each part has a place that does not depend on the message, so a message moves nothing. Where there is no room for everything, the message is cut off first,
/// and then whole items are left out, the lowest priority first.
pub(crate) fn render_status_bar(theme: &Theme, window: &mut Window, app: &mut App) -> impl IntoElement + use<> {
    let metrics = &theme.metrics;
    let earlier = app.try_global::<DrawnStatusBar>().cloned().unwrap_or_default();
    let items = status_bar_items(app, &earlier.running);
    let sizes: Vec<ItemSize> =
        items.iter().map(|placed| ItemSize { side: placed.side, width: placed.item.width(theme, window), priority: placed.item.priority() }).collect();
    let window_width = window.viewport_size().width;
    let without_room = items_without_room(&sizes, window_width - room_of_message(metrics), px(metrics.status_bar_running_smallest_gap.get()));
    let (groups, right_width) = widths_of_groups(&items, &sizes, &without_room);
    let running = earlier.running.arranged(&groups, running_room(metrics, window_width, right_width, &groups));
    let shown_groups = groups.iter().filter(|(_, width)| *width > Pixels::ZERO);
    let taken = shown_groups.filter_map(|(id, width)| Some(running.distance(id)? + *width)).fold(right_width, Pixels::max);
    let message_room = window_width - taken - px(metrics.status_bar_message_left.get() + metrics.status_bar_message_gap.get());
    let gap = px(metrics.status_bar_message_gap.get());
    let standing = StatusMessage::standing_text(app);
    let standing_width = standing.as_ref().map_or(Pixels::ZERO, |text| text_width(window, theme, text).ceil() + gap);
    let shows_message = standing.is_none() || StatusMessage::text(app) != StatusMessage::READY;
    let message = shows_message.then(|| render_message(theme, (message_room - standing_width).max(Pixels::ZERO), window, app));
    let standing = standing.map(|text| div().debug_selector(|| "status-bar-standing-text".to_owned()).flex_none().whitespace_nowrap().child(text));
    let DrawnItems { running: running_items, right, left_out } = render_items(&items, &without_room, theme, window, app);
    let bar = div()
        .relative()
        .h(px(metrics.status_bar_height.get()))
        .flex_none()
        .bg(to_color(fill_of(&theme.colors, DebugService::phase(app))))
        .text_color(to_color(theme.colors.status_bar_text))
        .child(part_of_bar().left(px(metrics.status_bar_message_left.get())).gap(gap).children(standing).children(message))
        .children(render_running(running_items, &running))
        .child(part_of_bar().right_0().children(right));
    let drawn = DrawnStatusBar { left_out, running };
    if earlier != drawn {
        app.set_global(drawn);
    }
    bar
}

/// Returns the fill of the status bar while the debugging session is in `phase`: a color of its own from the beginning of a session to its end
/// (DEBUGRUN-002, THEMEDARK-308).
const fn fill_of(colors: &ThemeColors, phase: DebugPhase) -> ThemeColor {
    if phase.is_session() { colors.status_bar_debugging_fill } else { colors.status_bar_fill }
}

/// Returns the status bar as state: its message with its command, and, while there are any, the items that features added, left to right (NOTDONE-006).
pub(crate) fn status_bar_state(app: &App) -> Value {
    let drawn = app.try_global::<DrawnStatusBar>().cloned().unwrap_or_default();
    let items: Vec<Value> = status_bar_items(app, &drawn.running)
        .iter()
        .enumerate()
        .map(|(index, placed)| placed.item.state(placed.side.as_str(), drawn.left_out.contains(&placed.item.key(index)), app))
        .collect();
    let command = StatusMessage::command_for_reader(app);
    present_fields(json!({
        "standingText": StatusMessage::standing_text_for_reader(app).as_deref(),
        "text": StatusMessage::text_for_reader(app).as_ref(),
        "command": command.map(CommandId::as_str),
        "isImplemented": command.map(|id| CommandDispatcher::is_implemented(app, id)),
        "isEnabled": command.map(|id| CommandDispatcher::is_enabled(app, id)),
        "items": (!items.is_empty()).then_some(items),
    }))
}

/// Returns the room that the message keeps while items can leave, with the space before and after it (MAINWIN-048).
const fn room_of_message(metrics: &ThemeMetrics) -> Pixels {
    px(metrics.status_bar_message_left.get() + metrics.status_bar_message_smallest_width.get() + metrics.status_bar_message_gap.get())
}

/// Returns the width of what is shown of each group of what runs, left to right, and that of the items at the right. The items with the indexes `without_room`
/// are not shown.
fn widths_of_groups(items: &[PlacedItem], sizes: &[ItemSize], without_room: &[usize]) -> (Vec<(&'static str, Pixels)>, Pixels) {
    let mut groups: Vec<(&'static str, Pixels)> = Vec::new();
    let mut right_width = Pixels::ZERO;
    for (index, (placed, size)) in items.iter().zip(sizes).enumerate() {
        let width = if without_room.contains(&index) { Pixels::ZERO } else { size.width };
        match (placed.side, groups.last_mut()) {
            (StatusBarSide::Right, _) => right_width += width,
            (StatusBarSide::Running, Some((id, sum))) if *id == placed.group => *sum += width,
            (StatusBarSide::Running, _) => groups.push((placed.group, width)),
        }
    }
    (groups, right_width)
}

/// Returns the room for what runs, `groups` with their widths, in a window `window_width` wide whose items at the right are `right_width` wide. The space after
/// what appears first gives way before the message gets less than its smallest width.
fn running_room(metrics: &ThemeMetrics, window_width: Pixels, right_width: Pixels, groups: &[(&'static str, Pixels)]) -> RunningRoom {
    let smallest_gap = px(metrics.status_bar_running_smallest_gap.get());
    let is_wide = window_width >= px(metrics.status_bar_running_wide_window.get());
    let wanted_gap = if is_wide { px(metrics.status_bar_running_gap.get()) } else { smallest_gap };
    let free = groups.iter().fold(window_width - room_of_message(metrics) - right_width, |room, (_, width)| room - *width);
    RunningRoom { window_width, right_width, first_gap: wanted_gap.min(free).max(smallest_gap), smallest_gap }
}

/// Returns `items` as elements, without those that have the indexes `without_room`.
fn render_items(items: &[PlacedItem], without_room: &[usize], theme: &Theme, window: &mut Window, app: &mut App) -> DrawnItems {
    let mut drawn = DrawnItems::default();
    for (index, placed) in items.iter().enumerate() {
        let key = placed.item.key(index);
        if without_room.contains(&index) {
            drawn.left_out.push(key);
            continue;
        }
        let element = placed.item.render(&key, theme, window, app);
        match placed.side {
            StatusBarSide::Running => drawn.running.push((placed.group, element)),
            StatusBarSide::Right => drawn.right.push(element),
        }
    }
    drawn
}

/// Returns an empty part of the status bar, over its full height, which takes its place from its left or its right edge.
fn part_of_bar() -> Div {
    div().absolute().top_0().h_full().flex().flex_row().items_center()
}

/// Returns the groups of what runs at their places in `running`. `elements` are their items, left to right, each with the identifier of its group.
fn render_running(elements: Vec<(&'static str, AnyElement)>, running: &RunningPlace) -> Vec<Div> {
    let mut groups: Vec<(&'static str, Vec<AnyElement>)> = Vec::new();
    for (id, element) in elements {
        match groups.last_mut() {
            Some((last, shown)) if *last == id => shown.push(element),
            _ => groups.push((id, vec![element])),
        }
    }
    groups.into_iter().filter_map(|(id, shown)| Some(part_of_bar().right(running.distance(id)?).children(shown))).collect()
}

/// Returns the message in one line, cut off where it needs more than `room`; a tooltip shows all of it then (MAINWIN-046). A press on one with a command leaves
/// the focus where it is (FILECMD-005).
fn render_message(theme: &Theme, room: Pixels, window: &mut Window, app: &mut App) -> impl IntoElement + use<> {
    let full_text = StatusMessage::text(app);
    let text = single_line(&full_text);
    let is_cut_off = text_width(window, theme, &text).ceil() > room;
    let mut message = div().id("status-bar-message").debug_selector(|| "status-bar-message".to_owned()).relative().flex_none().whitespace_nowrap().child(text);
    if is_cut_off {
        message = message.w(room).overflow_hidden().text_overflow(TextOverflow::Truncate(CUT_OFF_MARK.into()));
        message = TooltipMemory::attach(message, "status-bar-message", move |_| full_text.clone(), true, window, app);
    }
    let Some(command) = StatusMessage::command(app) else { return message };
    message = message.on_any_mouse_down(|_, press_window, _| press_window.prevent_default());
    if !CommandDispatcher::is_implemented(app, command) {
        message = message.text_color(to_color(theme.colors.not_implemented_text));
    }
    if CommandDispatcher::is_enabled(app, command) {
        message = message.on_click(move |_, _, click_app| run_clicked(command, click_app));
    }
    message
}

/// Returns the indexes of the items of `items` to leave out so that the others fit into `room`, which `gap_after_running` takes a part of while something that
/// runs is shown. Those with the lowest priority leave first, and of two with the same priority the one further left.
fn items_without_room(items: &[ItemSize], room: Pixels, gap_after_running: Pixels) -> Vec<usize> {
    let mut leaving: Vec<(u32, usize)> = items.iter().enumerate().filter_map(|(index, item)| Some((item.priority?, index))).collect();
    leaving.sort_unstable();
    let mut without_room = Vec::new();
    for (_, index) in leaving {
        let shown = || items.iter().enumerate().filter(|(other, _)| !without_room.contains(other)).map(|(_, item)| item);
        let gap = if shown().any(|item| item.side == StatusBarSide::Running) { gap_after_running } else { Pixels::ZERO };
        if shown().fold(gap, |sum, item| sum + item.width) <= room {
            break;
        }
        without_room.push(index);
    }
    without_room
}

#[cfg(test)]
#[path = "../tests/unit/status_bar.rs"]
mod tests;
