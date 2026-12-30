//! The [`TestBoxView`] view: what the box of a part of a reference hint shows of tests (TESTEXP-082).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, CommandDispatcher, HintBox, ListCell, ListColumn, ListRows as _, icon_of_size,
    to_color, to_pixels,
};

use crate::{
    method_tests::MethodTest,
    test_box::{BoxTests, TestBoxService},
    test_commands::{BOX_DEBUG, BOX_DEBUG_ALL, BOX_GO_TO_TEST, BOX_RUN, BOX_RUN_ALL, BOX_SELECT, BOX_SHOW_IN_TEST_EXPLORER},
    test_duration::duration_text,
};

/// How many rows show at most.
const MOST_ROWS: u8 = 7;

/// How many lines of a message show at most, before it scrolls.
const MOST_MESSAGE_LINES: u8 = 6;

/// How wide the borders of the box are together.
const BORDERS: f32 = 2.0;

/// The links of a box with one test, each with its selector.
const LINKS_OF_ONE: &[(&str, &str, CommandId)] =
    &[("test-box-run", "Run", BOX_RUN), ("test-box-debug", "Debug", BOX_DEBUG), ("test-box-show", "Show in Test Explorer", BOX_SHOW_IN_TEST_EXPLORER)];

/// The links of a box with a table.
const LINKS_OF_SEVERAL: &[(&str, &str, CommandId)] = &[
    ("test-box-run-all", "Run All", BOX_RUN_ALL),
    ("test-box-debug-all", "Debug All", BOX_DEBUG_ALL),
    ("test-box-run", "Run", BOX_RUN),
    ("test-box-debug", "Debug", BOX_DEBUG),
];

/// The view of the open box: one test, or a table of several.
#[derive(Debug)]
pub(crate) struct TestBoxView {
    /// What it shows.
    service: Entity<TestBoxService>,
    /// The table.
    list: Entity<ColumnList<BoxTests>>,
    /// The subscriptions to both.
    _subscriptions: [Subscription; 2],
}

impl TestBoxView {
    /// Creates the view of what `service` has open, whose keyboard is `focus`.
    pub(crate) fn hint_box(service: &Entity<TestBoxService>, focus: &FocusHandle, app: &mut App) -> HintBox {
        let view = app.new(|context| Self::new(service, focus.clone(), context));
        let (measured, keyed) = (service.clone(), view.clone());
        HintBox {
            view: view.into(),
            height: Rc::new(move |height_app| height_of(measured.read(height_app), &ActiveTheme::of(height_app))),
            key_down: Rc::new(move |event, _, key_app| {
                let list = keyed.read(key_app).list.clone();
                list.update(key_app, |shown, context| shown.key_down(event, context))
            }),
        }
    }

    /// Creates the view.
    fn new(service: &Entity<TestBoxService>, focus: FocusHandle, context: &mut Context<'_, Self>) -> Self {
        let theme = ActiveTheme::of(context);
        let (tests, selecting) = (service.read(context).box_tests(), service.clone());
        let content = table_content(&theme);
        let list = context.new(|_| {
            let created = ColumnList::new("test-box", content, tests, move |app| selecting.read(app).selection(), focus);
            created.with_row_height(theme.metrics.reference_list_row_height).with_background(theme.colors.reference_list_fill).with_hovered_rows()
        });
        let subscriptions = [
            context.observe(service, |this, shown, observer_context| {
                let tests = shown.read(observer_context).box_tests();
                this.list.update(observer_context, |list, list_context| list.set_rows(tests, None, list_context));
                observer_context.notify();
            }),
            context.subscribe(&list, |_, _, event: &ColumnListEvent<u64>, list_context| match event {
                ColumnListEvent::Selected { key, .. } => run_later(BOX_SELECT, CommandArguments::default().with("row", key.to_string()), list_context),
                ColumnListEvent::Activated(_) => run_later(BOX_GO_TO_TEST, CommandArguments::default(), list_context),
                // The box has no menu, and its table is neither sorted nor arranged.
                ColumnListEvent::ContextMenuRequested { .. }
                | ColumnListEvent::CheckClicked(_)
                | ColumnListEvent::HeadingClicked(_)
                | ColumnListEvent::FilterRequested(_)
                | ColumnListEvent::WidthsChanged
                | ColumnListEvent::ColumnMoved => {}
            }),
        ];
        Self { service: service.clone(), list, _subscriptions: subscriptions }
    }

    /// Returns what the box says of the one test `test`.
    fn render_test(test: &MethodTest, theme: &Theme, window: &Window) -> AnyElement {
        let metrics = &theme.metrics;
        let row = || div().flex_none().h(to_pixels(metrics.reference_list_row_height)).flex().items_center();
        let glyph = icon_of_size(test.state.icon(false), metrics.icon_size, window);
        let name = SharedString::from(test.item.fully_qualified_name.clone());
        let duration = test.duration_microseconds.map(|taken| row().child(format!("Duration: {}", duration_text(taken))));
        let message = test.message().map(|text| {
            let written = div().id("test-box-message").debug_selector(|| "test-box-message".to_owned()).flex_1().min_h_0().overflow_y_scroll();
            div().flex_1().min_h_0().flex().flex_col().child(row().child("Message:")).child(written.child(SharedString::from(text.to_owned())))
        });
        let heading = row().gap(to_pixels(metrics.reference_list_padding)).child(glyph).child(div().flex_1().min_w_0().truncate().child(name));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.reference_list_padding))
            .child(heading)
            .children(duration)
            .children(message)
            .into_any_element()
    }
}

impl Render for TestBoxView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let (content, links) = match self.service.read(context).only_test() {
            Some(test) => (Self::render_test(test, &theme, window), LINKS_OF_ONE),
            None => (div().flex_1().min_h_0().flex().child(div().flex_1().min_w_0().child(self.list.clone())).into_any_element(), LINKS_OF_SEVERAL),
        };
        let mut footer =
            div().flex_none().h(to_pixels(metrics.reference_list_footer_height)).flex().items_center().px(to_pixels(metrics.reference_list_padding));
        for (index, (selector, label, command)) in links.iter().enumerate() {
            if index > 0 {
                footer = footer.child(div().px(to_pixels(metrics.reference_list_padding)).text_color(to_color(theme.colors.text_secondary)).child("|"));
            }
            footer = footer.child(link(selector, label, *command, context));
        }
        div().size_full().flex().flex_col().pt(to_pixels(metrics.reference_list_padding)).child(content).child(footer)
    }
}

/// Returns how high the box is to be for what `service` has open.
fn height_of(service: &TestBoxService, theme: &Theme) -> Pixels {
    let metrics = &theme.metrics;
    let row = metrics.reference_list_row_height.get();
    let around = metrics.reference_list_padding.get() + metrics.reference_list_footer_height.get() + BORDERS;
    let content = match service.only_test() {
        Some(test) => {
            let lines = test.message().map_or(0, |message| at_most(message.lines().count(), MOST_MESSAGE_LINES).saturating_add(1));
            row * f32::from(1 + u8::from(test.duration_microseconds.is_some()) + lines)
        }
        None => metrics.column_heading_height.get() + row * f32::from(at_most(service.box_tests().row_count(), MOST_ROWS).max(1)),
    };
    px(content + around)
}

/// Returns `count`, or `most` when it is more.
fn at_most(count: usize, most: u8) -> u8 {
    u8::try_from(count).unwrap_or(most).min(most)
}

/// Returns the columns of the table: the glyph with the name, and the duration.
fn table_content(theme: &Theme) -> ColumnListContent<BoxTests> {
    ColumnListContent {
        columns: vec![
            ListColumn { id: "test", heading: "Test", width: ColumnWidth::Rest, has_tooltip: true },
            ListColumn { id: "duration", heading: "Duration", width: ColumnWidth::Fixed(theme.metrics.test_explorer_duration_width), has_tooltip: false },
        ],
        cells: |tests, position| {
            let Some(test) = tests.0.get(position) else { return Vec::new() };
            let duration = test.duration_microseconds.map_or_else(String::new, duration_text);
            vec![ListCell::text(&test.item.name).with_leading_icon(test.state.icon(false)), ListCell::text(&duration).aligned_right()]
        },
        full_text: |tests, position, column| {
            tests.0.get(position).filter(|_| column == "test").map(|test| SharedString::from(test.item.fully_qualified_name.clone()))
        },
    }
}

/// Returns `label` as a link that runs `command`: in the not-implemented red while that does nothing yet (AGENTS.md rule 30), and dimmed while it cannot run.
fn link(selector: &'static str, label: &'static str, command: CommandId, app: &App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let element = div().id(selector).debug_selector(move || selector.to_owned()).flex_none().child(label);
    let color = if !CommandDispatcher::is_implemented(app, command) {
        theme.colors.not_implemented_text
    } else if CommandDispatcher::is_enabled(app, command) {
        theme.colors.link_text
    } else {
        return element.text_color(to_color(theme.colors.text_disabled)).into_any_element();
    };
    element
        .text_color(to_color(color))
        .cursor_pointer()
        .hover(|style| style.underline())
        .on_click(move |_, _, click_app| run_later(command, CommandArguments::default(), click_app))
        .into_any_element()
}

/// Runs `command` with `arguments` after the current update.
fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |later_app| {
        let outcome = CommandDispatcher::run(command, &arguments, later_app);
        tracing::debug!(?outcome, "a command of the box with tests ran");
    });
}
