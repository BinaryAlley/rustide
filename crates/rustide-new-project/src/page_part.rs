//! What the second and the third page of the dialog for new projects are drawn with (NEWPROJ-020, NEWPROJ-035).

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, AppContext as _, Bounds, Context, Div, ElementId, Entity, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful, Styled as _,
    Subscription, Window, canvas, div, point, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, MenuChoice, MenuPopup, MenuPopupEvent, TextField, dialog_drop_down_box, dialog_text_box, icon, outlined_check_box, to_color, to_pixels,
};

use crate::{kind_card::kind_label, kind_row::KindRow};

/// Where something was drawn last.
pub(crate) type NotedPlace = Rc<Cell<Bounds<Pixels>>>;

/// An open list, with the subscription that closes it.
pub(crate) type OpenList = (Entity<MenuPopup>, Subscription);

/// What a control on a page is found as, whether it has the focus, and whether it can be used.
#[derive(Debug, Clone)]
pub(crate) struct ControlLook {
    /// What tests find it as.
    pub selector: SharedString,
    /// Whether it has the focus.
    pub is_focused: bool,
    /// Whether it can be used.
    pub is_enabled: bool,
}

/// Opens a list of `choices` below the box at `place`, whose rows tests find as `row_name` with their index behind it. `close` is called when it closes.
pub(crate) fn open_list<View: 'static>(
    choices: Vec<MenuChoice>,
    (place, row_name): (Bounds<Pixels>, &'static str),
    close: fn(&mut View),
    window: &mut Window,
    context: &mut Context<'_, View>,
) -> OpenList {
    let origin = point(place.left(), place.bottom() - px(1.0));
    let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(place.size.width, row_name));
    let subscription = context.subscribe(&popup, move |view, _, event: &MenuPopupEvent, popup_context| match event {
        MenuPopupEvent::Dismissed => {
            close(view);
            popup_context.notify();
        }
    });
    context.notify();
    (popup, subscription)
}

/// Returns the name of the kind in `row` with its labels, which tests find as `selector`.
pub(crate) fn kind_line(row: Option<&KindRow>, selector: &'static str, theme: &Theme) -> Div {
    let name = row.map_or_default(|row| row.kind.name.clone());
    let labels: Vec<Div> = row.map_or_else(Vec::new, |row| row.labels().map(|label| kind_label(label.to_owned(), theme)).collect());
    div()
        .debug_selector(move || selector.to_owned())
        .flex()
        .items_center()
        .gap(to_pixels(theme.metrics.project_kind_label_gap))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(to_pixels(theme.fonts.dialog_subheading_size))
                .line_height(to_pixels(theme.metrics.project_dialog_subheading_height))
                .child(name),
        )
        .children(labels)
}

/// Returns the box of `field` with `look`, with `example` while it is empty.
pub(crate) fn field_box(field: &Entity<TextField>, example: SharedString, look: &ControlLook, is_wrong: bool, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let selector = look.selector.to_string();
    dialog_text_box(field, example, window, app)
        .debug_selector(move || selector)
        .when(!look.is_enabled, |disabled| disabled.text_color(to_color(theme.colors.text_dim)))
        .when(is_wrong, |wrong| wrong.border_color(to_color(theme.colors.project_dialog_wrong_box)))
}

/// Returns the box of a list with `look` that shows `text`. It notes in `noted` where it is drawn, for the list to open there.
pub(crate) fn list_box(text: SharedString, look: &ControlLook, noted: &NotedPlace, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let selector = look.selector.to_string();
    dialog_drop_down_box(text, true, window, app)
        .debug_selector(move || selector)
        .when(!look.is_enabled, |disabled| disabled.text_color(to_color(theme.colors.text_dim)))
        .when(look.is_focused, |focused| focused.border_color(to_color(theme.colors.focus_outline)))
        .child(note_place(noted))
}

/// Returns a check box with `look` and `label` behind it.
pub(crate) fn check_row(label: SharedString, is_checked: bool, look: &ControlLook, theme: &Theme) -> Stateful<Div> {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let size = (metrics.options_check_box_size, metrics.options_check_box_size);
    let mark = if look.is_enabled { colors.dialog_check_box_mark } else { colors.text_dim };
    let square = outlined_check_box(is_checked, look.selector.clone(), size, colors.dialog_check_box_outline, mark);
    let outline = if look.is_focused { to_color(colors.focus_outline) } else { transparent_black() };
    let selector = look.selector.to_string();
    div()
        .id(ElementId::Name(look.selector.clone()))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(to_pixels(metrics.options_check_box_label_gap))
        .when(!look.is_enabled, |disabled| disabled.text_color(to_color(colors.text_dim)))
        .child(square)
        .child(div().border_1().border_color(outline).child(label))
}

/// Returns `content` below `label`, with the sentence `problem` below it if something is wrong.
pub(crate) fn labelled(label: Div, content: Div, problem: Option<Div>, theme: &Theme) -> Div {
    div().flex().flex_col().gap(to_pixels(theme.metrics.project_dialog_label_gap)).child(label).child(content).children(problem)
}

/// Returns `shown` as wide as the boxes of the pages are.
pub(crate) fn box_place(shown: Div, theme: &Theme) -> Div {
    div().flex_none().w(to_pixels(theme.metrics.project_dialog_box_width)).child(shown)
}

/// Returns the row called `name` that says `sentence` behind the sign `glyph`.
pub(crate) fn problem_row(name: impl Into<String>, glyph: &str, sentence: &str, theme: &Theme, window: &Window) -> Div {
    let name = name.into();
    div()
        .debug_selector(move || name)
        .flex()
        .gap(to_pixels(theme.metrics.project_kind_label_gap))
        .text_color(to_color(theme.colors.project_dialog_wrong_box))
        .child(div().flex_none().child(icon(glyph, window)))
        .child(div().flex_1().min_w_0().child(SharedString::from(sentence.to_owned())))
}

/// Returns what notes in `noted` where the element around it is drawn.
pub(crate) fn note_place(noted: &NotedPlace) -> Div {
    let noted = Rc::clone(noted);
    div().absolute().inset_0().child(canvas(move |bounds, _, _| noted.set(bounds), |_, (), _, _| {}).size_full())
}
