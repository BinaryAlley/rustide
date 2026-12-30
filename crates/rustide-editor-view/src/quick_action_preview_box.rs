//! The [`QuickActionPreviewBox`] type: the box beside the menu of the quick actions that shows what the selected action would change (QUICKACT-010).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Div, Font, HighlightStyle, InteractiveElement as _, InteractiveText, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, Size, StatefulInteractiveElement as _, Styled, StyledText, TextAlign, TextRun,
    UnderlineStyle, Window, canvas, div, point, prelude::FluentBuilder as _, px, size,
};
use rustide_editor::{EditorSettings, ZoomLevel};
use rustide_text::ComparedSide;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, ListScrollBar, Scrolled as _, character_width, editor_font, icon_of_size, severity_icon, to_color, to_pixels};
use rustide_workspace::Severity;

use crate::{
    comparison_frame::{ComparisonFrame, ComparisonMetrics, DifferingLine},
    comparison_modes::DifferenceDisplay,
    editor_frame::FrameRectangle,
    editor_geometry::{EditorGeometry, InheritanceMarginPlace, to_count, to_float},
    quick_action_preview::{PreviewLine, PreviewRow, QuickActionPreview},
};

/// How many lines of a message show before it is unfolded (QUICKACT-010).
const FOLDED_LINES: usize = 3;

/// A space at which no line is broken, for the room of the icon before the message.
const FIXED_SPACE: &str = "\u{a0}";

/// What stands above the code for a fix of an error or a warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewHeading {
    /// How bad it is.
    pub(crate) severity: Severity,
    /// The id of what is wrong, such as `CS0246`.
    pub(crate) id: String,
    /// What is wrong.
    pub(crate) message: String,
    /// Whether the id is a link to its help.
    pub(crate) has_help: bool,
}

/// What is called when a link is clicked.
pub(crate) type OpenLink = Rc<dyn Fn(&mut App)>;

/// What the links of the box open.
#[derive(Clone)]
pub(crate) struct PreviewLinks {
    /// Opens the help about the id in the heading.
    pub(crate) open_help: OpenLink,
    /// Opens the dialog Preview Changes (QUICKACT-011).
    pub(crate) open_changes: OpenLink,
}

/// The box with the preview.
pub(crate) struct QuickActionPreviewBox {
    /// What stands above the code.
    heading: Option<PreviewHeading>,
    /// What its links open.
    links: PreviewLinks,
    /// The rows with the code.
    rows: Rc<[PreviewRow]>,
    /// How many columns the widest row has.
    column_count: usize,
    /// The zoom of the editor, which the code has too.
    zoom: ZoomLevel,
    /// How large the box may be.
    largest: Size<Pixels>,
    /// The number of the link that the keys are at, from the top.
    link: Option<usize>,
    /// Whether all lines of a long message show.
    is_unfolded: bool,
    /// How far the code is scrolled.
    scroll: ScrollHandle,
    /// The scroll bar at the right of the code.
    vertical_bar: ListScrollBar,
    /// The scroll bar below it.
    horizontal_bar: ListScrollBar,
}

/// The sizes of the code and how it is drawn.
#[derive(Clone)]
struct CodeStyle {
    /// The font.
    font: Font,
    /// The size of the font at the zoom.
    font_size: Pixels,
    /// Where text is, as in an editor without margins.
    geometry: EditorGeometry,
    /// How differences are drawn.
    metrics: ComparisonMetrics,
    /// The room around the code.
    inset: f32,
}

impl QuickActionPreviewBox {
    /// Creates the box with `preview` below `heading`, whose code is drawn at `zoom` and whose links open `links`.
    pub(crate) fn new(preview: &QuickActionPreview, heading: Option<PreviewHeading>, zoom: ZoomLevel, links: PreviewLinks) -> Self {
        let rows = preview.rows();
        Self {
            heading,
            links,
            column_count: rows.iter().map(column_count).max().unwrap_or_default(),
            rows: rows.into(),
            zoom,
            largest: Size::default(),
            link: None,
            is_unfolded: false,
            scroll: ScrollHandle::new(),
            vertical_bar: ListScrollBar::default(),
            horizontal_bar: ListScrollBar::horizontal(),
        }
    }

    /// Takes over how large the box may be and the number of the link that the keys are at.
    pub(crate) fn set_place(&mut self, largest: Size<Pixels>, link: Option<usize>, context: &mut Context<'_, Self>) {
        if self.largest != largest || self.link != link {
            (self.largest, self.link) = (largest, link);
            context.notify();
        }
    }

    /// Returns whether the id in the heading is a link, the first one.
    fn has_help(&self) -> bool {
        self.heading.as_ref().is_some_and(|heading| heading.has_help)
    }

    /// Returns the link that opens the dialog Preview Changes, the last one.
    fn render_changes_link(&self, theme: &Theme) -> Div {
        let open_changes = Rc::clone(&self.links.open_changes);
        let link = div()
            .id("quick-action-preview-changes")
            .debug_selector(|| "quick-action-preview-changes".to_owned())
            .text_color(to_color(theme.colors.link_text))
            .cursor_pointer()
            .when(self.link == Some(usize::from(self.has_help())), Styled::underline)
            .child("Preview changes")
            .on_click(move |_, _, app| open_changes(app));
        let inset = to_pixels(theme.metrics.quick_action_preview_heading_inset);
        div().flex_none().flex().px(inset).pb(inset).child(link)
    }

    /// Returns how the code is drawn.
    fn code_style(&self, theme: &Theme, window: &Window, app: &mut App) -> CodeStyle {
        let scale = self.zoom.factor();
        let (font, font_size) = (editor_font(&theme.fonts, window, app), px(theme.fonts.editor_size.get() * scale));
        let width = character_width(&font, font_size, window);
        let geometry = EditorGeometry::new(&theme.metrics, &EditorSettings::default(), self.zoom, width, 1, InheritanceMarginPlace::Hidden);
        let geometry = EditorGeometry { text_left: theme.metrics.quick_action_preview_code_left.get(), ..geometry };
        let metrics = ComparisonMetrics::of(&theme.metrics, scale, DifferenceDisplay::WholeLine);
        CodeStyle { font, font_size, geometry, metrics, inset: theme.metrics.quick_action_preview_code_inset.get() }
    }

    /// Returns the icon, the id and the message of `heading`, over the width `room`, with a line below it (QUICKACT-010).
    fn render_heading(&self, heading: &PreviewHeading, room: Pixels, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let (inset, gap) = (to_pixels(metrics.quick_action_preview_heading_inset), to_pixels(metrics.quick_action_preview_heading_gap));
        let (font_size, line_height) = (to_pixels(theme.fonts.user_interface_size), to_pixels(metrics.completion_description_line_height));
        let space = rustide_user_interface::text_width(window, theme, FIXED_SPACE).max(px(1.0));
        let spaces = to_count(((to_pixels(metrics.icon_size) + gap) / space).ceil());
        let before = FIXED_SPACE.repeat(spaces);
        let id = before.len()..before.len().saturating_add(heading.id.len());
        let text = SharedString::from(format!("{before}{}{}{}", heading.id, FIXED_SPACE.repeat(2), heading.message));
        let width = (room - inset * 2.0).max(px(0.0));
        let line_count = line_count(&text, width, font_size, theme, window);
        let underline =
            (heading.has_help && self.link == Some(0)).then(|| UnderlineStyle { thickness: px(1.0), color: Some(to_color(colors.link_text)), wavy: false });
        let link = HighlightStyle { color: Some(to_color(colors.link_text)), underline, ..HighlightStyle::default() };
        let highlights = heading.has_help.then(|| (id.clone(), link));
        let mut message = InteractiveText::new("quick-action-preview-message", StyledText::new(text).with_highlights(highlights));
        if heading.has_help {
            let open_help = Rc::clone(&self.links.open_help);
            message = message.on_click(vec![id], move |_, _, app| open_help(app));
        }
        let is_long = line_count > FOLDED_LINES;
        let shown_lines = if self.is_unfolded { line_count } else { line_count.min(FOLDED_LINES) };
        let icon = div().absolute().left(inset).top(inset).child(icon_of_size(severity_icon(heading.severity), metrics.icon_size, window));
        let folded = div().w(width).h(line_height * to_float(shown_lines)).line_height(line_height).overflow_hidden().child(message);
        let unfold = is_long.then(|| self.render_unfold_button(theme, context));
        div()
            .debug_selector(|| "quick-action-preview-heading".to_owned())
            .relative()
            .flex_none()
            .p(inset)
            .border_b_1()
            .border_color(to_color(colors.quick_action_heading_line))
            .child(icon)
            .child(folded)
            .children(unfold)
    }

    /// Returns the button that shows all lines of a long message, or its first ones again.
    fn render_unfold_button(&self, theme: &Theme, context: &Context<'_, Self>) -> impl IntoElement + use<> {
        let unfold = context.listener(|this, _, _, click_context| {
            this.is_unfolded = !this.is_unfolded;
            click_context.notify();
        });
        div()
            .id("quick-action-preview-unfold")
            .debug_selector(|| "quick-action-preview-unfold".to_owned())
            .text_color(to_color(theme.colors.link_text))
            .cursor_pointer()
            .child(if self.is_unfolded { "Show less" } else { "Show more" })
            .on_click(unfold)
    }

    /// Returns the code on its ground, which scrolls where the box is not large enough for it. The box is `width` wide inside its frame.
    fn render_code(&self, style: &CodeStyle, (code_width, width): (f32, Pixels), theme: &Theme, context: &Context<'_, Self>) -> Div {
        let inset = to_pixels(theme.metrics.quick_action_preview_inset);
        let height = to_float(self.rows.len()) * style.geometry.line_height + style.inset * 2.0;
        let (is_tall, is_wide) = (self.vertical_bar.is_needed(&self.scroll), px(code_width) > width - inset * 2.0);
        let room = |is_needed: bool| px(if is_needed { ListScrollBar::WIDTH } else { 0.0 });
        let vertical = is_tall.then(|| {
            let bar = self.vertical_bar.render(
                &self.scroll.with_rows_of(px(style.geometry.line_height)),
                "quick-action-preview-scroll-bar",
                |this: &mut Self| &mut this.vertical_bar,
                theme,
                context,
            );
            div().absolute().top_0().right_0().bottom(room(is_wide)).w(room(true)).child(bar)
        });
        let horizontal = is_wide.then(|| {
            let selector = "quick-action-preview-horizontal-scroll-bar";
            let bar = self.horizontal_bar.render(&self.scroll, selector, |this: &mut Self| &mut this.horizontal_bar, theme, context);
            div().absolute().left_0().bottom_0().right(room(is_tall)).h(room(true)).child(bar)
        });
        let (rows, painted_style, painted_theme) = (Rc::clone(&self.rows), style.clone(), theme.clone());
        let code = canvas(|_, _, _| {}, move |bounds, (), window, app| paint_code(&rows, bounds, &painted_style, &painted_theme, window, app));
        let scrolled = div().id("quick-action-preview-code").absolute().top_0().left_0().right(room(is_tall)).bottom(room(is_wide));
        let scrolled = scrolled.overflow_scroll().track_scroll(&self.scroll).child(code.flex_none().min_w_full().w(px(code_width)).h(px(height)));
        div()
            .debug_selector(|| "quick-action-preview-ground".to_owned())
            .relative()
            .flex_shrink(1.0)
            .min_h_0()
            .m(inset)
            .h(px(height) + room(is_wide))
            .bg(to_color(theme.colors.editor_surface))
            .child(scrolled)
            .child(self.vertical_bar.keep_in_step(&self.scroll, is_tall, context))
            .children(vertical)
            .children(horizontal)
            .children((is_tall && is_wide).then(|| ListScrollBar::corner("quick-action-preview-scroll-bar-corner", theme)))
    }
}

impl Render for QuickActionPreviewBox {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let style = self.code_style(&theme, window, context);
        let code_width = style.geometry.text_left + to_float(self.column_count.saturating_add(1)) * style.geometry.character_width + style.inset;
        let around = px(2.0) + to_pixels(metrics.quick_action_preview_inset) * 2.0;
        let width = (px(code_width) + around).max(to_pixels(metrics.quick_action_preview_least_width)).min(self.largest.width);
        let room = width - px(2.0);
        let heading = self.heading.as_ref().map(|heading| self.render_heading(heading, room, &theme, window, context));
        let code = self.render_code(&style, (code_width, room), &theme, context);
        div()
            .debug_selector(|| "quick-action-preview".to_owned())
            .flex()
            .flex_col()
            .w(width)
            .max_h(self.largest.height)
            .overflow_hidden()
            .bg(to_color(colors.menu_fill))
            .border_1()
            .border_color(to_color(colors.menu_border))
            .text_color(to_color(colors.text_secondary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .children(heading)
            .child(code)
            .child(self.render_changes_link(&theme))
    }
}

/// Returns how many lines `text` takes when it is `width` wide in the font of the user interface.
fn line_count(text: &SharedString, width: Pixels, font_size: Pixels, theme: &Theme, window: &Window) -> usize {
    let font = gpui::font(theme.fonts.user_interface_family);
    let run = TextRun { len: text.len(), font, color: to_color(theme.colors.text_secondary), background_color: None, underline: None, strikethrough: None };
    let shaped = window.text_system().shape_text(text.clone(), font_size, &[run], Some(width), None);
    shaped.map_or(1, |lines| lines.iter().map(|line| line.wrap_boundaries().len().saturating_add(1)).sum())
}

/// Returns the text of `row` when it is no line of code, or what it has of one.
fn text_of(row: &PreviewRow) -> SharedString {
    match row {
        PreviewRow::FileName(name) => name.clone().into(),
        PreviewRow::Gap => "...".into(),
        PreviewRow::Code(line) => line.text.clone().into(),
        PreviewRow::Omitted(1) => "1 more line is not shown.".into(),
        PreviewRow::Omitted(count) => format!("{count} more lines are not shown.").into(),
    }
}

/// Returns how many columns `row` has.
fn column_count(row: &PreviewRow) -> usize {
    if let PreviewRow::Code(line) = row { line.column_count() } else { text_of(row).chars().count() }
}

/// Paints those of `rows` that are in sight, in an area at `bounds`: the fills, signs and changed words as a comparison has them, and the code over them.
fn paint_code(rows: &[PreviewRow], bounds: Bounds<Pixels>, style: &CodeStyle, theme: &Theme, window: &mut Window, app: &mut App) {
    let line_height = style.geometry.line_height;
    let top_of = |row: usize| style.inset + to_float(row) * line_height;
    let seen = window.content_mask().bounds;
    let first = to_count((f32::from(seen.top() - bounds.top()) - style.inset) / line_height);
    let end = to_count(((f32::from(seen.bottom() - bounds.top()) - style.inset) / line_height).ceil()).min(rows.len());
    let shown: Vec<(usize, &PreviewRow)> = rows.iter().enumerate().take(end).skip(first).collect();
    let at = |left: f32, top: f32| bounds.origin + point(px(left), px(top));
    let right = f32::from(bounds.size.width) - style.inset;
    for side in [ComparedSide::Left, ComparedSide::Right] {
        let of_side = shown.iter().filter_map(|(row, found)| match found {
            PreviewRow::Code(line) if line.changed_side == Some(side) => Some((top_of(*row), line)),
            PreviewRow::Code(_) | PreviewRow::FileName(_) | PreviewRow::Gap | PreviewRow::Omitted(_) => None,
        });
        frame_of(side, of_side, &style.geometry).paint((&style.geometry, style.metrics, &theme.colors), (right, 0.0), &at, window);
    }
    let area = Bounds::new(bounds.origin, size(px(right), bounds.size.height));
    window.with_content_mask(Some(ContentMask { bounds: area }), |masked| {
        for (row, found) in shown {
            paint_text(found, at(style.geometry.text_left, top_of(row)), style, theme, masked, app);
        }
    });
}

/// Returns what a comparison adds for `lines` of `side`, each with its top.
fn frame_of<'line>(side: ComparedSide, lines: impl Iterator<Item = (f32, &'line PreviewLine)>, geometry: &EditorGeometry) -> ComparisonFrame {
    let left_of = |column: usize| geometry.text_left + to_float(column) * geometry.character_width;
    let mut frame = ComparisonFrame { side, lines: Vec::new(), words: Vec::new(), fillers: Vec::new() };
    for (top, line) in lines {
        frame.lines.push(DifferingLine {
            top,
            height: geometry.line_height,
            row_top: top,
            has_words: !line.words.is_empty(),
            text_right: left_of(line.column_count()),
            joins_above: false,
            joins_below: false,
        });
        let place = |word: &Range<usize>| {
            let (left, right) = (left_of(word.start), left_of(word.end));
            FrameRectangle { left, top, width: right - left, height: geometry.line_height }
        };
        frame.words.extend(line.words.iter().map(place));
    }
    frame
}

/// Paints the text of `row` at `origin`, code in the colors of its classifications.
fn paint_text(row: &PreviewRow, origin: Point<Pixels>, style: &CodeStyle, theme: &Theme, window: &mut Window, app: &mut App) {
    let text = text_of(row);
    let run = |length: usize, color: ThemeColor| TextRun {
        len: length,
        font: style.font.clone(),
        color: to_color(color),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let plain = theme.colors.editor_text;
    let mut runs = Vec::new();
    let mut end = 0;
    let classifications = if let PreviewRow::Code(line) = row { line.classifications.as_slice() } else { &[] };
    for (range, classification) in classifications.iter().filter(|(range, _)| range.end <= text.len()) {
        // Pieces that are over another one keep the color of the first.
        let start = range.start.max(end);
        if start >= range.end {
            continue;
        }
        if start > end {
            runs.push(run(start - end, plain));
        }
        let color = theme.classification_styles.style_for(classification.name()).map_or(plain, |found| found.color);
        runs.push(run(range.end - start, color));
        end = range.end;
    }
    if end < text.len() {
        runs.push(run(text.len() - end, plain));
    }
    if text.is_empty() {
        return;
    }
    let line = window.text_system().shape_line(text, style.font_size, &runs, None);
    if let Err(error) = line.paint(origin, px(style.geometry.line_height), TextAlign::Left, None, window, app) {
        tracing::warn!(%error, "a line of the preview of a quick action could not be painted");
    }
}

/// Returns `preview` as an element that is at most as large as `largest`, whose link number `link` is marked.
pub(crate) fn preview_element(preview: &gpui::Entity<QuickActionPreviewBox>, largest: Size<Pixels>, link: Option<usize>, app: &mut App) -> AnyElement {
    preview.update(app, |shown, context| shown.set_place(largest, link, context));
    preview.clone().into_any_element()
}
