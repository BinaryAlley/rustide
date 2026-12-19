//! The status bar at the bottom of the main window: its message and the items that features add (MAINWIN-033 to MAINWIN-036).

use gpui::{
    App, Div, Global, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use rustide_commands::CommandId;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, StatusBarSide, StatusMessage,
    status_bar_group::status_bar_items,
    status_bar_item::{present_fields, run_clicked},
    to_color,
};

/// Where the message starts, from the window's left edge.
const MESSAGE_LEFT: f32 = 28.0;

/// The keys ([`StatusBarItem::key`](crate::StatusBarItem::key)) of the items that the last drawing left out for lack of room.
#[derive(Debug, PartialEq, Eq)]
struct LeftOutItems(Vec<SharedString>);

impl Global for LeftOutItems {}

/// Returns the status bar: its message, the items of the left side after it, and those of the right side at the right end.
///
/// Where there is no room for everything, the message is cut off first, and then whole items are left out, the lowest priority first.
pub(crate) fn render_status_bar(theme: &Theme, window: &mut Window, app: &mut App) -> impl IntoElement + use<> {
    let items = status_bar_items(app);
    let sizes: Vec<(Pixels, Option<u32>)> = items.iter().map(|(_, item)| (item.width(theme, window), item.priority())).collect();
    let without_room = items_without_room(&sizes, window.viewport_size().width - px(MESSAGE_LEFT));
    let (mut left, mut right, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    for (index, (side, item)) in items.into_iter().enumerate() {
        let key = item.key(index);
        if without_room.contains(&index) {
            left_out.push(key);
            continue;
        }
        let element = item.render(&key, theme, window, app);
        match side {
            StatusBarSide::Left => left.push(element),
            StatusBarSide::Right => right.push(element),
        }
    }
    if app.try_global::<LeftOutItems>().map_or(!left_out.is_empty(), |recorded| recorded.0 != left_out) {
        app.set_global(LeftOutItems(left_out));
    }
    div()
        .flex()
        .flex_row()
        .items_center()
        .h(px(theme.metrics.status_bar_height.get()))
        .flex_none()
        .pl(px(MESSAGE_LEFT))
        .bg(to_color(theme.colors.status_bar_fill))
        .text_color(to_color(theme.colors.status_bar_text))
        .child(render_message(theme, app))
        .children(left)
        .child(div().flex_1())
        .children(right)
}

/// Returns the status bar as state: its message with its command, and, while there are any, the items that features added, left to right (NOTDONE-006).
pub(crate) fn status_bar_state(app: &App) -> Value {
    let left_out = app.try_global::<LeftOutItems>();
    let items: Vec<Value> = status_bar_items(app)
        .iter()
        .enumerate()
        .map(|(index, (side, item))| item.state(side.as_str(), left_out.is_some_and(|recorded| recorded.0.contains(&item.key(index))), app))
        .collect();
    let command = StatusMessage::command(app);
    present_fields(json!({
        "text": StatusMessage::text(app).as_ref(),
        "command": command.map(CommandId::as_str),
        "isImplemented": command.map(|id| CommandDispatcher::is_implemented(app, id)),
        "isEnabled": command.map(|id| CommandDispatcher::is_enabled(app, id)),
        "items": (!items.is_empty()).then_some(items),
    }))
}

/// Returns the message, which gives way to the items where room is short. A press on one with a command leaves the focus where it is (FILECMD-005).
fn render_message(theme: &Theme, app: &App) -> Stateful<Div> {
    let message = div().id("status-bar-message").debug_selector(|| "status-bar-message".to_owned()).min_w_0().truncate().child(StatusMessage::text(app));
    let Some(command) = StatusMessage::command(app) else { return message };
    let mut clickable = message.on_any_mouse_down(|_, press_window, _| press_window.prevent_default());
    if !CommandDispatcher::is_implemented(app, command) {
        clickable = clickable.text_color(to_color(theme.colors.not_implemented_text));
    }
    if CommandDispatcher::is_enabled(app, command) {
        clickable = clickable.on_click(move |_, _, click_app| run_clicked(command, click_app));
    }
    clickable
}

/// Returns the indexes of the items to leave out so that the others fit into `room`. `items` are the width of each and its priority, which is `None` for one
/// that always shows. Those with the lowest priority leave first, and of two with the same priority the one further left.
fn items_without_room(items: &[(Pixels, Option<u32>)], room: Pixels) -> Vec<usize> {
    let mut needed = items.iter().fold(px(0.0), |sum, (width, _)| sum + *width);
    let mut leaving: Vec<(u32, usize, Pixels)> =
        items.iter().enumerate().filter_map(|(index, (width, priority))| priority.map(|value| (value, index, *width))).collect();
    leaving.sort_unstable_by_key(|(priority, index, _)| (*priority, *index));
    let mut without_room = Vec::new();
    for (_, index, width) in leaving {
        if needed <= room {
            break;
        }
        needed -= width;
        without_room.push(index);
    }
    without_room
}
