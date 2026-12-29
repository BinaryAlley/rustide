//! How the overview draws what stands out in the texts and values of a snapshot (MEMPROF-067).

use gpui::{AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div};
use rustide_commands::{CommandArguments, CommandId};
use rustide_heap_snapshot::ObjectNumber;
use rustide_theme::Theme;
use rustide_user_interface::{group_digits, to_color, to_pixels};
use rustide_workspace::KeptHeap;

use crate::{
    command_link::command_link,
    content_findings::{ContentFinding, ContentFindings, quoted_text, unnamed},
    numbers::to_count,
    overview_view::{WAITING, heading},
    profiler_commands::run_later,
    shown_overview::ShownOverview,
    size_label::{size_label, sizes_label},
    snapshot_commands::OPEN_OBJECT,
    table_rows::RowKey,
    type_text::TypeText,
    view_commands::{OPEN_EMPTY_ARRAYS, OPEN_EQUAL_STRINGS, OPEN_EVENT_HANDLERS},
};

/// What the overview of a snapshot without contents says in place of these findings.
const WITHOUT_CONTENTS: &str =
    "Equal strings, nearly empty arrays and event handlers that hold objects are found only in a snapshot with contents. The arrow at Take Snapshot takes one.";

/// One finding as it is drawn.
struct DrawnFinding {
    /// What it is about.
    finding: ContentFinding,
    /// The command that opens all of its objects.
    command: CommandId,
    /// The name of its element for tests.
    selector: &'static str,
    /// Why it matters.
    explanation: &'static str,
    /// What its size says, such as "wasted by".
    size_words: &'static str,
    /// The heading of the column with the sizes.
    size_heading: &'static str,
    /// How large it is.
    bytes: u64,
    /// How many objects it has.
    object_count: u64,
    /// Its largest groups or objects.
    rows: Vec<DrawnRow>,
    /// How many more there are.
    more: u64,
}

impl DrawnFinding {
    /// Returns how much memory it is about, where `write` writes a size. The link with the number of its objects follows.
    fn sum_text(&self, write: fn(u64) -> String) -> String {
        format!("{} {}", write(self.bytes), self.size_words)
    }
}

/// A group or an object of a finding.
struct DrawnRow {
    /// The text or the type.
    text: String,
    /// Its size.
    bytes: u64,
    /// How many objects it has, or how many elements an array.
    count: u64,
    /// What a double-click runs.
    command: CommandId,
    /// The argument of the command.
    argument: (&'static str, String),
}

/// Returns the three findings of `overview`, or a line that says why they are not there.
pub(crate) fn render_content_findings(overview: &ShownOverview, theme: &Theme, app: &App) -> Vec<AnyElement> {
    let line = |text: String| {
        let row = div().debug_selector(|| "memory-profiler-contents-message".to_owned()).text_color(to_color(theme.colors.text_secondary));
        vec![row.child(text).into_any_element()]
    };
    let heap = overview.heap();
    if !heap.has_contents() {
        return line(WITHOUT_CONTENTS.to_owned());
    }
    if let Some(problem) = overview.contents_problem() {
        return line(problem.to_owned());
    }
    let Some(found) = overview.contents() else {
        let share = overview.contents_percent().map_or_default(|percent| format!(" {percent} %"));
        return line(format!("The texts and values are being looked through...{share}"));
    };
    let mut parts = vec![render(equal_strings(heap, found), theme, app), render(empty_arrays(heap, found), theme, app)];
    parts.push(event_handlers(heap, found).map_or_else(
        || {
            let waiting = div().text_color(to_color(theme.colors.text_secondary)).child(WAITING);
            div().child(heading(ContentFinding::EventHandlers.heading())).child(waiting).into_any_element()
        },
        |drawn| render(drawn, theme, app),
    ));
    parts
}

/// Returns the finding about strings with the same text.
fn equal_strings(heap: &KeptHeap, found: &ContentFindings) -> DrawnFinding {
    let strings = &found.strings;
    let named = strings.groups().iter().take(crate::content_findings::NAMED_COUNT).zip(1_u32..);
    let rows = named.map(|(group, number)| DrawnRow {
        text: quoted_text(heap, group.first),
        bytes: group.wasted_bytes,
        count: group.object_count,
        command: OPEN_EQUAL_STRINGS,
        argument: ("group", number.to_string()),
    });
    DrawnFinding {
        finding: ContentFinding::EqualStrings(None),
        command: OPEN_EQUAL_STRINGS,
        selector: "memory-profiler-equal-strings",
        explanation: "The same text is in memory several times. One string for each text would be enough, so all others are wasted.",
        size_words: "wasted by",
        size_heading: "Wasted",
        bytes: strings.wasted_bytes(),
        object_count: to_count(strings.string_count()),
        rows: rows.collect(),
        more: unnamed(strings.groups().len()),
    }
}

/// Returns the finding about arrays that are nearly empty.
fn empty_arrays(heap: &KeptHeap, found: &ContentFindings) -> DrawnFinding {
    let arrays = &found.arrays;
    let object_count = arrays.arrays.total.object_count;
    let rows = arrays.largest.iter().map(|array| {
        let elements = heap.values_of(array.object).map_or(0, |values| values.element_count());
        object_row(heap, array.object, array.wasted_bytes, elements)
    });
    DrawnFinding {
        finding: ContentFinding::EmptyArrays,
        command: OPEN_EMPTY_ARRAYS,
        selector: "memory-profiler-nearly-empty-arrays",
        explanation: "At least three quarters of the elements of these arrays are zero. Smaller arrays, or ones that grow when they have to, would take less.",
        size_words: "wasted by",
        size_heading: "Wasted",
        bytes: arrays.wasted_bytes,
        object_count,
        rows: rows.collect(),
        more: object_count.saturating_sub(to_count(arrays.largest.len())),
    }
}

/// Returns the finding about objects that only delegates hold, once it is known.
fn event_handlers(heap: &KeptHeap, found: &ContentFindings) -> Option<DrawnFinding> {
    let handlers = found.handlers.as_ref()?;
    let object_count = handlers.objects.total.object_count;
    let rows = handlers.largest.iter().map(|object| object_row(heap, *object, heap.retained_size_of(*object).unwrap_or_default(), 1));
    Some(DrawnFinding {
        finding: ContentFinding::EventHandlers,
        command: OPEN_EVENT_HANDLERS,
        selector: "memory-profiler-event-handlers",
        explanation: "Only delegates hold these objects. Often an event still has a handler that nobody removed, and removing it would free them.",
        size_words: "retained by",
        size_heading: "Retained",
        bytes: handlers.retained_bytes,
        object_count,
        rows: rows.collect(),
        more: object_count.saturating_sub(to_count(handlers.largest.len())),
    })
}

/// Returns the row of `object`, whose size is `bytes` and whose last column is `count`.
fn object_row(heap: &KeptHeap, object: ObjectNumber, bytes: u64, count: u64) -> DrawnRow {
    let name = heap.type_of(object).map_or_default(|kind| TypeText::of(heap, kind).name);
    let address = heap.address_of(object).map_or_default(|known| format!("0x{known:X}"));
    let argument = ("row", RowKey::Object(object.get()).text());
    DrawnRow { text: format!("{name} at {address}"), bytes, count, command: OPEN_OBJECT, argument }
}

/// Returns `drawn` as an element: what it is and how large at the left, and its largest parts at the right.
fn render(drawn: DrawnFinding, theme: &Theme, app: &App) -> AnyElement {
    let (dim, gap) = (to_color(theme.colors.text_secondary), to_pixels(theme.metrics.list_cell_inset));
    let title = drawn.finding.heading();
    let page = div().debug_selector(move || drawn.selector.to_owned()).flex().flex_col();
    if drawn.object_count == 0 {
        return page.child(div().text_color(dim).child(format!("{title}: nothing was found."))).into_any_element();
    }
    let noun = if drawn.object_count == 1 { "object" } else { "objects" };
    let count = format!("{} {noun}", group_digits(&drawn.object_count.to_string()));
    let link = command_link(drawn.command, "found", &count, CommandArguments::default(), theme, app);
    let sum = div().flex().gap(gap).child(sizes_label(format!("{}-size", drawn.selector), |write| drawn.sum_text(write))).child(link);
    let text = div().flex_1().min_w_0().flex().flex_col().child(heading(title)).child(drawn.explanation).child(sum);
    let count_heading = if drawn.finding == ContentFinding::EmptyArrays { "Elements" } else { "Count" };
    let head = columns(String::new(), drawn.size_heading, count_heading.to_owned(), theme).text_color(dim);
    let rows = drawn.rows.into_iter().enumerate().map(|(place, row)| render_row(drawn.selector, place, row, theme));
    let more = (drawn.more > 0).then(|| div().text_color(dim).child(format!("{} more", group_digits(&drawn.more.to_string()))));
    let list = div().flex_1().min_w_0().flex().flex_col().child(head).children(rows).children(more);
    page.child(div().flex().gap(gap + gap).child(text).child(list)).into_any_element()
}

/// Returns the row at `place` of the finding whose element is called `selector`, which a double-click opens.
fn render_row(selector: &'static str, place: usize, row: DrawnRow, theme: &Theme) -> AnyElement {
    let DrawnRow { text, bytes, count, command, argument: (name, value) } = row;
    let row_selector = format!("{selector}-{place}");
    columns(text, size_label(format!("{selector}-size-{place}"), bytes), group_digits(&count.to_string()), theme)
        .id((selector, place))
        .debug_selector(move || row_selector)
        .on_click(move |event, _, click_app| {
            if event.click_count() >= 2 {
                run_later(command, CommandArguments::default().with(name, value.clone()), click_app);
            }
        })
        .into_any_element()
}

/// Returns a line with `text` and two columns at its right.
fn columns(text: String, size: impl IntoElement, count: String, theme: &Theme) -> Div {
    let width = to_pixels(theme.metrics.memory_profiler_finding_column_width);
    let column = || div().flex_none().w(width).truncate().text_right();
    let name = div().flex_1().min_w_0().truncate().child(text);
    div().flex().gap(to_pixels(theme.metrics.list_cell_inset)).child(name).child(column().child(size)).child(column().child(count))
}

#[cfg(test)]
#[path = "../tests/unit/content_findings_view.rs"]
mod tests;
