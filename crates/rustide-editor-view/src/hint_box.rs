//! The parts that a feature puts into the line of a reference hint, and the box that one of them opens (REFHINT-070, REFHINT-071).

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Global, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, anchored, deferred, div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandError};
use rustide_editor::{EditorModel, ReferenceHint};
use rustide_text::{Bias, ByteOffset, LineIndex, TextVersion};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, CLOSE_HINT_BOX, CommandDispatcher, CommandHandler, HintBox, HintPart, HintPartChanges, HintParts, HintedDeclaration, PopupFocus, PressBeside,
    TooltipView, icon_of_size, popup_backdrop, popup_panel, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_popup::POPUP_PRIORITY,
    editor_frame::EditorFrame,
    editor_painter::EditorPaint,
    hint_layout::HintTarget,
    reference_list::{close_reference_list, hint_above, hint_at_caret, shown_hints},
    reference_list_box::{HintPlace, box_place_of_height, render_pointer},
    symbol_results_window::run_later,
};

/// The box that a feature wants open at a hint of an editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WantedHintBox {
    /// What tells it apart from the boxes before.
    number: u64,
    /// Where the name of the declaration begins, in the text at a version.
    name: (ByteOffset, TextVersion),
    /// The id of the part.
    part: &'static str,
}

/// The one box that is open in the application.
#[derive(Debug, Default)]
struct OpenHintBox {
    /// The editor that shows it.
    editor: Option<WeakEntity<EditorView>>,
    /// How many boxes were opened.
    count: u64,
}

impl Global for OpenHintBox {}

/// Registers the command that closes the box.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_hint_box(app: &mut App) -> Result<(), CommandError> {
    let run: CommandHandler = Rc::new(|_, run_app| if close_hint_box(run_app) { Ok(()) } else { Err("No box of a reference hint is open.".to_owned()) });
    CommandDispatcher::register(app, Command::new(CLOSE_HINT_BOX, "Close Box of Reference Hint"), Some(run))?;
    let is_open = |enabled_app: &App| enabled_app.try_global::<OpenHintBox>().is_some_and(|open| open.editor.is_some());
    CommandDispatcher::set_enablement(app, CLOSE_HINT_BOX, Rc::new(is_open));
    Ok(())
}

/// Closes the open box and tells its feature. Returns whether there was one.
pub(crate) fn close_hint_box(app: &mut App) -> bool {
    let Some(editor) = app.default_global::<OpenHintBox>().editor.take() else { return false };
    forget_box_of(&editor, app);
    if let Some(parts) = HintParts::of(app) {
        (parts.box_closed)(app);
    }
    true
}

/// Makes `editor` want no box any more.
fn forget_box_of(editor: &WeakEntity<EditorView>, app: &mut App) {
    let forgotten = editor.update(app, |view, context| {
        view.hint_box = None;
        context.notify();
    });
    if let Err(error) = forgotten {
        tracing::debug!(%error, "an editor closed before the box of its hint");
    }
}

impl EditorView {
    /// Draws the parts again when they change, while the returned subscription is kept.
    pub(crate) fn follow_hint_parts(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<HintPartChanges>(|this, parts_context| {
            this.follow_counting(parts_context);
            parts_context.notify();
        })
    }

    /// Returns the member that `hint` of `model` stands above, or `None` for a type and in an editor inside another one, which no command can name.
    pub(crate) fn member_of_hint(&self, model: &EditorModel, hint: &ReferenceHint) -> Option<HintedDeclaration> {
        if self.embedding.is_inside() {
            return None;
        }
        let name = &hint.declaration.name;
        let holder = model.navigation_outline()?.type_at(name.start).filter(|holder| holder.name.start != name.start)?;
        Some(HintedDeclaration {
            path: Arc::from(self.file_path()),
            line: hint.line,
            type_name: holder.full_name.clone(),
            member_name: model.snapshot().text_in(name.clone()).ok()?.into_owned(),
            callers: Arc::clone(&hint.callers),
        })
    }

    /// Returns the parts that a feature has for `hint` of `model`.
    pub(crate) fn parts_of_hint(&self, model: &EditorModel, hint: &ReferenceHint, app: &App) -> Vec<HintPart> {
        let Some(parts) = HintParts::of(app) else { return Vec::new() };
        self.member_of_hint(model, hint).map(|member| (parts.parts_of)(&member, app)).unwrap_or_default()
    }

    /// Adds the parts of features to the hints of `frame`.
    pub(crate) fn add_hint_parts(&self, model: &EditorModel, frame: &mut EditorFrame, app: &App) {
        for shown in &mut frame.hints {
            if let Some(hint) = model.outlining().reference_hints().at_line(shown.line) {
                shown.parts = self.parts_of_hint(model, hint, app);
            }
        }
    }

    /// Returns the parts of `hint` for automation (REFHINT-041).
    pub(crate) fn hint_parts_state(&self, model: &EditorModel, hint: &ReferenceHint, app: &App) -> Vec<Value> {
        let state_of =
            |part: HintPart| json!({ "id": part.id, "place": part.place.name(), "text": part.text, "tooltip": part.tooltip, "command": part.command.as_str() });
        self.parts_of_hint(model, hint, app).into_iter().map(state_of).collect()
    }

    /// Returns the glyphs of the parts that `paint` paints, over the text canvas, each with the tooltip of its part.
    pub(crate) fn render_hint_parts(paint: &EditorPaint, window: &Window) -> Vec<AnyElement> {
        let mut elements = Vec::new();
        for hint in &paint.frame.hints {
            let layout = hint.layout(paint, window);
            for part in &hint.parts {
                let Some(place) = layout.place_of(HintTarget::Part(part.id)) else { continue };
                let selector = format!("reference-hint-{}-{}", part.id, hint.line.get().saturating_add(1));
                let drawn = icon_of_size(part.icon, LogicalPixels::new(paint.hint_glyph), window);
                let element = div()
                    .id(ElementId::Name(selector.clone().into()))
                    .debug_selector(move || selector)
                    .absolute()
                    .left(px(hint.left + place.start))
                    .top(px(hint.top))
                    .w(px(place.end - place.start))
                    .h(px(paint.geometry.hint_height))
                    .flex()
                    .items_center()
                    .tooltip(TooltipView::builder(part.tooltip.clone()))
                    .child(drawn);
                elements.push(element.into_any_element());
            }
        }
        elements
    }

    /// Returns the member whose hint is above `line`, or the innermost one that the caret is in.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn member_with_hint(&self, line: Option<LineIndex>) -> Result<HintedDeclaration, String> {
        let model = self.model().ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        match line {
            Some(line) => hint_above(model, line)
                .and_then(|hint| self.member_of_hint(model, hint))
                .ok_or_else(|| format!("No reference hint of a member is above line {}.", line.get().saturating_add(1))),
            None => hint_at_caret(model)
                .and_then(|hint| self.member_of_hint(model, hint))
                .ok_or_else(|| "The caret is in no member with a reference hint.".to_owned()),
        }
    }

    /// Opens the box of the part `part` at the hint above `line` with the next drawing, in place of any other box (REFHINT-071).
    ///
    /// # Errors
    ///
    /// Returns that there is no such hint.
    pub(crate) fn want_hint_box(&mut self, line: LineIndex, part: &'static str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let model = self.model().ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        let hint = hint_above(model, line).ok_or_else(|| format!("No reference hint is above line {}.", line.get().saturating_add(1)))?;
        let (name, row) = ((hint.declaration.name.start, model.version()), model.outlining().display_map().row_of_line(line));
        let this = context.weak_entity();
        let open = context.default_global::<OpenHintBox>();
        open.count = open.count.saturating_add(1);
        let (number, before) = (open.count, open.editor.replace(this.clone()));
        self.hint_box = Some(WantedHintBox { number, name, part });
        self.reveal_hint_above(row);
        context.defer(move |app| {
            close_reference_list(app);
            if let Some(other) = before.filter(|editor| *editor != this) {
                forget_box_of(&other, app);
            }
        });
        context.notify();
        Ok(())
    }

    /// Closes the box of this editor, because the document is not on the screen any more. It runs after the current update.
    pub(crate) fn close_own_hint_box(&mut self, app: &mut App) {
        self.hint_box_view = None;
        if let Some(WantedHintBox { number, .. }) = self.hint_box.take() {
            app.defer(move |closing_app| {
                // Another editor may have opened one meanwhile.
                if closing_app.default_global::<OpenHintBox>().count == number {
                    close_hint_box(closing_app);
                }
            });
        }
    }

    /// Returns the hint that `wanted` is about, unless edits took it away or it is hidden.
    fn hint_of_box(&self, wanted: &WantedHintBox) -> Option<&ReferenceHint> {
        let model = self.model()?;
        let start = model.map_offset(wanted.name.0, wanted.name.1, Bias::Right).ok()?;
        shown_hints(model).find(|hint| hint.declaration.name.start == start)
    }

    /// Opens the wanted box, moves it with its hint, or closes it once none is wanted or its hint is gone.
    pub(crate) fn sync_hint_box(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let wanted = self.hint_box;
        let hint = wanted.as_ref().and_then(|known| self.hint_of_box(known));
        if wanted.is_some() && hint.is_none() && self.model().is_some() {
            self.close_own_hint_box(context);
            return;
        }
        let place = wanted.zip(hint).and_then(|(known, above)| self.hint_place(above, HintTarget::Part(known.part), window, context));
        if let Some(shown) = self.hint_box_view.clone() {
            if wanted.is_some_and(|known| shown.read(context).wanted == known) {
                if let Some(place) = place {
                    shown.update(context, |frame, _| frame.place = place);
                }
                return;
            }
            self.hint_box_view = None;
            let focus = shown.read(context).focus.clone();
            if focus.handle().is_focused(window) {
                window.defer(context, move |deferred_window, app| focus.give_back(deferred_window, app));
            }
        }
        let Some((wanted, place)) = wanted.zip(place) else { return };
        let view = context.weak_entity();
        window.defer(context, move |deferred_window, app| {
            if let Err(error) = view.update(app, |editor, editor_context| editor.create_hint_box(wanted, place, deferred_window, editor_context)) {
                tracing::debug!(%error, "an editor closed before the box of its hint opened");
            }
        });
    }

    /// Creates the box `wanted` at `place`, unless that was done or another one is wanted by now.
    fn create_hint_box(&mut self, wanted: WantedHintBox, place: HintPlace, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.hint_box != Some(wanted) || self.hint_box_view.is_some() {
            return;
        }
        window.focus(&self.focus_handle, context);
        let press_beside = Self::press_beside_menus(context);
        let focus = PopupFocus::take(window, context);
        let Some(content) = HintParts::of(context).and_then(|parts| (parts.box_view)(focus.handle(), window, context)) else {
            focus.give_back(window, context);
            self.close_own_hint_box(context);
            return;
        };
        self.hint_box_view = Some(context.new(|_| HintBoxFrame { wanted, content, place, focus, press_beside }));
        context.notify();
    }
}

/// The box over the text with the view of a feature. It has the keyboard while it is open.
#[derive(Debug)]
pub(crate) struct HintBoxFrame {
    /// Which box it is.
    wanted: WantedHintBox,
    /// What it shows.
    content: HintBox,
    /// Where its part is.
    place: HintPlace,
    /// The keyboard of the box, and what had it before.
    focus: PopupFocus,
    /// What the editor does with a press beside the box.
    press_beside: PressBeside,
}

impl HintBoxFrame {
    /// Handles a key: Esc closes the box, and the feature has the others.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            run_later(CLOSE_HINT_BOX, CommandArguments::default(), context);
        } else if !(self.content.key_down)(event, window, context) {
            return;
        }
        context.stop_propagation();
    }

    /// Returns the box with its pointer at `self.place`.
    fn render_content(&self, theme: &Theme, window: &Window, app: &App) -> impl IntoElement {
        let place = box_place_of_height(self.place, (self.content.height)(app), window.viewport_size(), theme);
        let tip = to_pixels(theme.metrics.reference_list_pointer_height);
        let origin = if place.is_above { place.bounds.origin } else { point(place.bounds.left(), place.bounds.top() - tip) };
        let panel = popup_panel(theme)
            .id("hint-box")
            .debug_selector(|| "hint-box".to_owned())
            .occlude()
            .absolute()
            .left_0()
            .top(if place.is_above { px(0.0) } else { tip })
            .w(place.bounds.size.width)
            .h(place.bounds.size.height)
            .bg(to_color(theme.colors.reference_list_fill))
            .border_color(to_color(theme.colors.reference_list_border))
            .child(self.content.view.clone());
        let content = div().relative().w(place.bounds.size.width).h(place.bounds.size.height + tip).child(panel).child(render_pointer(place, theme));
        deferred(anchored().position(origin).child(content)).with_priority(POPUP_PRIORITY)
    }
}

impl Render for HintBoxFrame {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (focus, press_beside) = (self.focus.clone(), self.press_beside.clone());
        let backdrop = popup_backdrop(window, move |event, press_window, app| {
            focus.give_back(press_window, app);
            run_later(CLOSE_HINT_BOX, CommandArguments::default(), app);
            press_beside.hand_on(event, press_window, app);
        });
        div()
            .id("hint-box-popup")
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .child(backdrop)
            .child(self.render_content(&theme, window, context))
    }
}
