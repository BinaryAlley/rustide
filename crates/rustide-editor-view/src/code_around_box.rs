//! The [`CodeAroundBox`] type: the box with the lines around the result under the pointer (FINDREF-011).

use std::{sync::Arc, time::Duration};

use gpui::{
    AnyElement, App, AvailableSpace, Context, Font, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Size, Styled as _, Task,
    Window, canvas, deferred, div, point, px,
};
use rustide_text::{TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, SystemEncoding, editor_font, main_document_well, to_color, to_pixels};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{code_around::CodeAround, completion_popup::POPUP_PRIORITY, language_support::classifier_for, symbol_results::SymbolResults};

/// How long the pointer rests on a row before its file is looked at, so that passing over the rows reads nothing.
const REST_TIME: Duration = Duration::from_millis(100);

/// A view with rows of results that shows the lines around the one under the pointer.
pub(crate) trait ShowsCodeAround: 'static {
    /// Returns the place of its box.
    fn code_box(&mut self) -> &mut Option<CodeAroundBox>;
}

/// The box of the row under the pointer, from the moment the pointer came there.
#[derive(Debug)]
pub(crate) struct CodeAroundBox {
    /// The position among all places of the one that the row shows.
    pub(crate) index: usize,
    /// The lines, once they are there.
    code: Option<CodeAround>,
    /// Where the pointer was when the box was drawn first. The box stays there.
    pointer: Option<Point<Pixels>>,
    /// The work that finds the lines. Dropping it ends it.
    _work: Task<()>,
}

impl CodeAroundBox {
    /// Begins to find the lines around the place with the position `index` among those of `results`: in the open document, or in the file. Returns `None`
    /// when there is no such place.
    pub(crate) fn for_place<View: ShowsCodeAround>(index: usize, results: &SymbolResults, context: &Context<'_, View>) -> Option<Self> {
        let entry = results.places().get(index)?;
        let (path, parts, name) = (Arc::clone(&entry.file.path), entry.code_parts.clone(), results.places().span(entry));
        let open_text = main_document_well(context).and_then(|documents| documents.read(context).find(&path)?.text_snapshot(context));
        let (classifier, detection) = (classifier_for(context, &path), SystemEncoding::detection(context));
        let work = context.spawn(async move |window, task_context| {
            task_context.background_executor().timer(REST_TIME).await;
            let finding = task_context.background_executor().spawn(async move {
                let read = || TextFile::read_as(&path, detection).ok().map(|file| TextSnapshot::new(&file.text, TextVersion::default()));
                CodeAround::new(&open_text.or_else(read)?, classifier.as_ref(), &name, &parts)
            });
            let code = finding.await;
            let shown = window.update(task_context, |this, update_context| {
                if let Some(shown_box) = this.code_box().as_mut().filter(|shown_box| shown_box.index == index) {
                    shown_box.code = code;
                    update_context.notify();
                }
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "a results window closed before the lines around a result were found");
            }
        });
        Some(Self { index, code: None, pointer: None, _work: work })
    }

    /// Returns the lines that show, as the state has them.
    pub(crate) fn state(&self) -> Value {
        self.code.as_ref().map_or(Value::Null, |code| json!(code.texts().collect::<Vec<_>>()))
    }

    /// Returns the box to draw, below the pointer or above it where there is no room, or `None` while there are no lines.
    pub(crate) fn render(&mut self, window: &Window, app: &mut App) -> Option<AnyElement> {
        let code = self.code.as_ref()?;
        let pointer = *self.pointer.get_or_insert_with(|| window.mouse_position());
        let theme = ActiveTheme::of(app);
        let (room, gap) = (window.viewport_size(), to_pixels(theme.metrics.symbol_results_box_gap));
        let font = editor_font(&theme.fonts, window, app);
        let mut content = box_with(code, room.width.min(to_pixels(theme.metrics.symbol_information_maximum_width)), font, &theme);
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                let taken = content.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                let below = pointer.y + gap;
                let top = if below + taken.height <= room.height { below } else { (pointer.y - gap - taken.height).max(px(0.0)) };
                content.prepaint_at(point(pointer.x.min(room.width - taken.width).max(px(0.0)), top), prepaint_window, prepaint_app);
                content
            },
            |_, mut drawn, paint_window, paint_app| drawn.paint(paint_window, paint_app),
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }
}

/// Returns the box with the lines of `code` in the font of the editor, at most `largest_width` wide. A longer line is cut off.
fn box_with(code: &CodeAround, largest_width: Pixels, font: Font, theme: &Theme) -> AnyElement {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let line = |text| div().min_h(to_pixels(metrics.editor_line_height)).whitespace_nowrap().child(text);
    div()
        .debug_selector(|| "symbol-results-code-box".to_owned())
        .flex()
        .flex_col()
        .overflow_hidden()
        .max_w(largest_width)
        .px(to_pixels(metrics.symbol_information_text_inset))
        .py(to_pixels(metrics.symbol_information_line_inset))
        .bg(to_color(colors.completion_description_fill))
        .border(to_pixels(metrics.completion_border_width))
        .border_color(to_color(colors.completion_description_border))
        .text_color(to_color(colors.completion_description_text))
        .font(font)
        .text_size(to_pixels(theme.fonts.editor_size))
        .line_height(to_pixels(metrics.editor_line_height))
        .children(code.styled_lines(theme).into_iter().map(line))
        .into_any_element()
}
