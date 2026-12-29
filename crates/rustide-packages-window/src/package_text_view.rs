//! The [`PackageTextView`] type: draws the README and the license of a package (NUGET-026, NUGET-081).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable, FontStyle, FontWeight, HighlightStyle, InteractiveElement as _, InteractiveText, IntoElement,
    ListAlignment, ListState, ParentElement as _, Render, SharedString, Styled as _, StyledText, Task, UnderlineStyle, Window, div, list, px, relative,
};
use rustide_commands::CommandArguments;
use rustide_theme::LogicalPixels;
use rustide_user_interface::{ActiveTheme, ListScrollBar, TooltipView, editor_font, to_color, to_pixels};

use crate::{
    harmless_text::harmless_line,
    inline_markdown::{InlineText, SpanStyle},
    markdown::{TextBlock, read_markdown, read_plain_text},
    package_answers::PackageWords,
    packages_view_commands::OPEN_LINK,
    view_parts::run,
};

/// How far beyond what is in view the text is laid out, so that scrolling shows no gaps.
const LAID_OUT_BEYOND: f32 = 400.0;

/// What tells one text from another: the name and the version of the package, what the text is, and how long.
type TextKey = (String, String, &'static str, usize);

/// Draws a text, only as much of it as is in view.
pub(crate) struct PackageTextView {
    /// Which text it is, or `None` while there is none.
    key: Option<TextKey>,
    /// Its blocks, once they are read.
    blocks: Rc<[TextBlock]>,
    /// Where the blocks stand.
    list: ListState,
    /// The scroll bar.
    bar: ListScrollBar,
    /// The keyboard focus of the text.
    focus: FocusHandle,
    /// The task that reads the text.
    reading: Option<Task<()>>,
}

impl PackageTextView {
    /// Creates the view without a text.
    pub(crate) fn new(context: &Context<'_, Self>) -> Self {
        Self {
            key: None,
            blocks: Rc::from([]),
            list: ListState::new(0, ListAlignment::Top, px(LAID_OUT_BEYOND)),
            bar: ListScrollBar::default(),
            focus: context.focus_handle(),
            reading: None,
        }
    }

    /// Shows `words`, the text `kind` of the package `name` in `version`. It is read in the background, as Markdown when `is_markdown` says so.
    pub(crate) fn show(&mut self, (name, version, kind): (&str, &str, &'static str), words: &PackageWords, is_markdown: bool, context: &mut Context<'_, Self>) {
        let key = (name.to_owned(), version.to_owned(), kind, words.text.len());
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.key = Some(key);
        self.take(Vec::new());
        let (text, is_cut) = (words.text.clone(), words.is_cut);
        self.reading = Some(context.spawn(async move |view, task_context| {
            let read = async move { if is_markdown { read_markdown(&text, is_cut) } else { read_plain_text(&text, is_cut) } };
            let blocks = task_context.background_executor().spawn(read).await;
            let taken = view.update(task_context, |this, view_context| {
                this.take(blocks);
                view_context.notify();
            });
            if taken.is_err() {
                tracing::debug!("a NuGet window was closed before a text was read");
            }
        }));
    }

    /// Shows `blocks` from the beginning.
    fn take(&mut self, blocks: Vec<TextBlock>) {
        self.blocks = blocks.into();
        self.list.reset(self.blocks.len());
    }
}

impl Focusable for PackageTextView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PackageTextView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let blocks = Rc::clone(&self.blocks);
        let rows = list(self.list.clone(), move |place, window, app| {
            blocks.get(place).map_or_else(|| div().into_any_element(), |block| render_block(place, block, window, app))
        });
        let bar = self.bar.render(&self.list, "packages-text-scroll-bar", |this: &mut Self| &mut this.bar, &theme, context);
        div()
            .id("packages-text")
            .debug_selector(|| "packages-text".to_owned())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .child(rows.size_full().pr(px(ListScrollBar::WIDTH)))
            .child(bar)
    }
}

/// Draws the block `block`, the one at `place`.
fn render_block(place: usize, block: &TextBlock, window: &Window, app: &mut App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let (gap, indent) = (to_pixels(metrics.packages_text_gap), to_pixels(metrics.packages_text_indent));
    let around = div().w_full().pb(gap);
    let code_font = editor_font(&theme.fonts, window, app);
    match block {
        TextBlock::Heading(level, text) => {
            let size = heading_size(*level, app);
            around.pt(gap).text_size(to_pixels(size)).line_height(relative(1.3)).font_weight(FontWeight::BOLD).child(render_text((place, 0), text, app))
        }
        TextBlock::Paragraph(text) => around.child(render_text((place, 0), text, app)),
        TextBlock::Item { depth, marker, text } => {
            let left = (0..*depth).fold(px(0.0), |left, _| left + indent);
            let sign = div().flex_none().min_w(indent).pr(gap / 2.0).child(marker.clone());
            around.pl(left).flex().items_start().child(sign).child(div().flex_1().min_w_0().child(render_text((place, 0), text, app)))
        }
        TextBlock::Quotation(text) => {
            let quoted = div().pl(gap).border_l_2().border_color(to_color(colors.packages_line)).text_color(to_color(colors.text_secondary));
            around.child(quoted.child(render_text((place, 0), text, app)))
        }
        TextBlock::Code(line) => div().w_full().px(gap).bg(to_color(colors.packages_code_fill)).font(code_font).child(line_text(line)),
        TextBlock::Plain(line) => div().w_full().child(line_text(line)),
        TextBlock::TableRow { is_heading, cells } => {
            let row = div().w_full().flex().border_b_1().border_color(to_color(colors.pane_border));
            let weight = if *is_heading { FontWeight::BOLD } else { FontWeight::NORMAL };
            let cell = |(column, text)| div().flex_1().min_w_0().p(gap / 2.0).child(render_text((place, column), text, app));
            row.font_weight(weight).children(cells.iter().enumerate().map(cell))
        }
        TextBlock::Rule => around.child(div().h_px().w_full().bg(to_color(colors.pane_border))),
    }
    .into_any_element()
}

/// Returns `line`, or a space for an empty one, so that it is as tall as the others.
fn line_text(line: &str) -> SharedString {
    if line.is_empty() { " ".into() } else { line.to_owned().into() }
}

/// Returns the size of the text of a heading.
fn heading_size(level: usize, app: &App) -> LogicalPixels {
    let metrics = &ActiveTheme::of(app).metrics;
    match level {
        0 | 1 => metrics.packages_large_text_heading,
        2 => metrics.packages_middle_text_heading,
        _ => metrics.packages_small_text_heading,
    }
}

/// Draws `text`, whose links open their pages (NUGET-027). `place` tells it apart from the other texts.
fn render_text((block, cell): (usize, usize), text: &InlineText, app: &App) -> AnyElement {
    let colors = &ActiveTheme::of(app).colors;
    let highlight = |style: &SpanStyle| HighlightStyle {
        color: style.link.is_some().then(|| to_color(colors.link_text)),
        font_weight: style.is_bold.then_some(FontWeight::BOLD),
        font_style: style.is_italic.then_some(FontStyle::Italic),
        background_color: style.is_code.then(|| to_color(colors.packages_code_fill)),
        underline: style.link.is_some().then(|| UnderlineStyle { thickness: px(1.0), ..UnderlineStyle::default() }),
        ..HighlightStyle::default()
    };
    let styled =
        StyledText::new(text.text.clone()).with_highlights(text.spans.iter().map(|(range, style)| (range.clone(), highlight(style))).collect::<Vec<_>>());
    let links: Vec<_> = text.spans.iter().filter_map(|(range, style)| Some((range.clone(), style.link.clone()?))).collect();
    if links.is_empty() {
        return styled.into_any_element();
    }
    let ranges = links.iter().map(|(range, _)| range.clone()).collect();
    let shown_links = links.clone();
    InteractiveText::new(SharedString::from(format!("packages-text-{block}-{cell}")), styled)
        .on_click(ranges, move |link, _, click_app| {
            if let Some((_, address)) = links.get(link) {
                run(OPEN_LINK, &CommandArguments::default().with("address", address.clone()), click_app);
            }
        })
        .tooltip(move |character, window, tooltip_app| {
            let (_, address) = shown_links.iter().find(|(range, _)| range.contains(&character))?;
            Some(TooltipView::builder(harmless_line(address))(window, tooltip_app))
        })
        .into_any_element()
}
