//! The [`text_drop_area`] function and the [`TextDropArea`] type: a part of a window that takes text which is dragged there from somewhere else in Rustide.

use std::{
    cell::RefCell,
    fmt,
    rc::{Rc, Weak},
};

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Global, Hitbox, HitboxBehavior, IntoElement as _, Pixels, Point, Size, Styled as _, Window, canvas, point, px,
};
use rustide_platform::NativeWindow;

use crate::{FloatingHost, MainWindow, screen_places::position_in_window};

/// Says whether an area takes text now.
type CanTake = Rc<dyn Fn(&App) -> bool>;

/// Takes the text that was dropped on an area.
type Take = Rc<dyn Fn(&str, &mut App)>;

/// A part of a window that takes text ([`text_drop_area`]).
pub struct TextDropArea {
    /// What it is called.
    name: &'static str,
    /// The window that it is drawn in.
    window: AnyWindowHandle,
    /// Where it was drawn last.
    hitbox: RefCell<Option<Hitbox>>,
    /// Says whether it takes text now.
    can_take: CanTake,
    /// Takes the text.
    take: Take,
}

impl fmt::Debug for TextDropArea {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextDropArea").field("name", &self.name).finish_non_exhaustive()
    }
}

impl TextDropArea {
    /// Returns what the area is called.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Gives the area the `text` that was dropped on it.
    pub fn take(&self, text: &str, app: &mut App) {
        (self.take)(text, app);
    }

    /// Returns whether the area is what the pointer is on when it is at `position` in the area's own `window`.
    fn is_at(&self, position: Point<Pixels>, window: &Window) -> bool {
        self.hitbox.borrow().as_ref().is_some_and(|hitbox| hitbox.is_hovered_at(position, window))
    }
}

/// The areas that are drawn. The windows that draw them keep them, so one that is not drawn any more is gone.
#[derive(Default)]
struct DrawnAreas(Vec<Weak<TextDropArea>>);

impl Global for DrawnAreas {}

/// Returns an element that makes the part of the window that its parent covers take dragged text, for as long as it is drawn. The parent has a place of its own
/// (`relative`), and what stands in it goes on hearing of the mouse.
///
/// This is the extension point for text that is dropped. Its contract:
///
/// - **What a feature gives:** a `name`, which no other area has and which the state of a drag shows; whether it `can_take` text now; and what it does to
///   `take` some, which runs a command, as every action of the mouse does.
/// - **What it gets in return:** the text that is selected in an editor, or that a row of a list stands for ([`crate::ListRows::dragged_text`]), when the user
///   drops it there, from any window of Rustide. The place that it comes from keeps it. A list does not drop its own rows on the area of its own name.
/// - **What it may rely on:** both functions are called on the user interface thread while nothing of a list or an editor is being changed, but for `can_take`,
///   which answers from memory only, because it is asked each time the pointer moves. `take` is called only when `can_take` said yes last. Under Wayland, where
///   no program knows the places of its windows, only text from the same window comes.
pub fn text_drop_area(name: &'static str, can_take: impl Fn(&App) -> bool + 'static, take: impl Fn(&str, &mut App) + 'static) -> AnyElement {
    let remember = move |bounds, window: &mut Window, app: &mut App| {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let drawn = window.use_keyed_state(name, app, |drawing_window, context| {
            let drawn_in = drawing_window.window_handle();
            let area = Rc::new(TextDropArea { name, window: drawn_in, hitbox: RefCell::default(), can_take: Rc::new(can_take), take: Rc::new(take) });
            let areas = &mut context.default_global::<DrawnAreas>().0;
            areas.retain(|known| known.strong_count() > 0);
            areas.push(Rc::downgrade(&area));
            area
        });
        drawn.read(app).hitbox.replace(Some(hitbox));
    };
    canvas(remember, |_, (), _, _| {}).absolute().top_0().left_0().size_full().into_any_element()
}

/// Returns the area that takes what is dropped at `position` in `window`, which may be in another window of Rustide, or `None` when none does there. The area
/// called `own_name`, that of the list which the text comes from, does not count.
pub fn text_drop_area_at(position: Point<Pixels>, own_name: Option<&str>, window: &Window, app: &mut App) -> Option<Rc<TextDropArea>> {
    let drawn = app.try_global::<DrawnAreas>().map_or_default(|areas| areas.0.iter().filter_map(Weak::upgrade).collect::<Vec<_>>());
    let areas: Vec<Rc<TextDropArea>> = drawn.into_iter().filter(|area| Some(area.name) != own_name && (area.can_take)(app)).collect();
    if areas.is_empty() {
        return None;
    }
    let own_window = window.window_handle();
    let in_window = |shown: AnyWindowHandle, place: Point<Pixels>, drawn_window: &Window| {
        areas.iter().find(|area| area.window == shown && area.is_at(place, drawn_window)).map(Rc::clone)
    };
    let is_alone = FloatingHost::of(app) == FloatingHost::MainWindow || app.windows().len() <= 1;
    if is_alone {
        return in_window(own_window, position, window);
    }
    let pointer = ScreenPointer::at(position, window);
    for shown in windows_from_the_front(own_window, app) {
        let found = if shown == own_window {
            pointer.place_in(window).map(|place| in_window(shown, place, window))
        } else {
            // A window that is being closed has no place any more.
            shown.update(app, |_, other, _| pointer.place_in(other).map(|place| in_window(shown, place, other))).ok().flatten()
        };
        if let Some(area) = found {
            return area;
        }
    }
    None
}

/// Returns the windows of Rustide, those that float before the main one, in front of which they stand, and the window `own`, in which the user drags, before
/// others of its kind.
fn windows_from_the_front(own: AnyWindowHandle, app: &App) -> Vec<AnyWindowHandle> {
    let mut windows = app.windows();
    windows.sort_by_key(|window| (window.downcast::<MainWindow>().is_some(), *window != own));
    windows
}

/// Where the pointer is on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ScreenPointer {
    /// In physical pixels, where the system tells which window is under it.
    Physical(i32, i32),
    /// In logical pixels, as gpui tells the places of windows.
    Logical(Point<Pixels>),
}

impl ScreenPointer {
    /// Returns where the pointer is when it is at `position` in `window`.
    fn at(position: Point<Pixels>, window: &Window) -> Self {
        let origin = NativeWindow::of(window).and_then(|native| native.content_origin().ok());
        origin.map_or_else(
            || Self::Logical(logical_content(window).origin + position),
            |(left, top)| {
                let place = Bounds::new(position, Size::default()).to_device_pixels(window.scale_factor()).origin;
                Self::Physical(left.saturating_add(place.x.into()), top.saturating_add(place.y.into()))
            },
        )
    }

    /// Returns where the pointer is in `window`, or `None` when it is not on it, as far as the system tells which window is in front.
    fn place_in(self, window: &Window) -> Option<Point<Pixels>> {
        match self {
            Self::Physical(left, top) => {
                let native = NativeWindow::of(window)?;
                let is_on_it = native.is_topmost_at(left, top, &[]).unwrap_or(false);
                let origin = is_on_it.then(|| native.content_origin().ok())??;
                Some(position_in_window((left, top), origin, window.scale_factor()))
            }
            Self::Logical(place) => {
                let content = logical_content(window);
                content.contains(&place).then(|| place - content.origin)
            }
        }
    }
}

/// Returns where the content of `window` is on the screen, in logical pixels: below its title bar, when the system draws one.
fn logical_content(window: &Window) -> Bounds<Pixels> {
    let (whole, content) = (window.bounds(), window.viewport_size());
    let title_height = (whole.size.height - content.height).max(px(0.0));
    Bounds::new(point(whole.left(), whole.top() + title_height), content)
}
