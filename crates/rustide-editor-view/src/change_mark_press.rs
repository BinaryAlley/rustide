//! What a press on a change mark in the margin does: it opens the comparison with the last commit below the change (COMPARE-088, COMPARE-094).

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, Pixels, Point, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, div, point, px,
};
use rustide_commands::{CommandArguments, CommandError, CommandId};
use rustide_text::LineIndex;
use rustide_user_interface::{ChangeMarkKind, CommandDispatcher, Setting, SettingsRegistry, TooltipView};

use crate::{EditorView, change_tracking::FrameChangeMark, editor_geometry::EditorGeometry, peek_definition::run_in_strip, peek_difference::PEEK_DIFFERENCE};

/// How the comparison opens from the margin (COMPARE-094).
pub(crate) const OPEN_FROM_MARGIN: Setting<OpenFromMargin> = Setting {
    name: "comparison.open-from-margin",
    default: OpenFromMargin::SingleClick,
    description: "What opens the comparison with the last commit from a change mark in the margin: singleClick, doubleClick or off.",
};

/// Which press on a change mark opens the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OpenFromMargin {
    /// One click.
    #[default]
    SingleClick,
    /// Two clicks.
    DoubleClick,
    /// None. A mark is as the margin around it.
    Off,
}

impl OpenFromMargin {
    /// Returns whether the press number `clicks` in a row opens the comparison.
    const fn opens(self, clicks: usize) -> bool {
        match self {
            Self::SingleClick => clicks == 1,
            Self::DoubleClick => clicks == 2,
            Self::Off => false,
        }
    }

    /// Returns whether that press belongs to the mark alone, so that it does not select the line as one in the margin does.
    const fn keeps(self, clicks: usize) -> bool {
        match self {
            Self::SingleClick => true,
            Self::DoubleClick => clicks == 2,
            Self::Off => false,
        }
    }
}

/// Registers the setting.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_open_from_margin(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &OPEN_FROM_MARGIN).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

/// Returns an invisible element over each change mark of `view` with its tooltip (EDITOR-133). A press on a mark of the changes since the last commit opens
/// the comparison with that. Without a `view`, as in a comparison, a press on a mark is one in the margin.
pub(crate) fn change_mark_elements(marks: &[FrameChangeMark], geometry: &EditorGeometry, view: Option<&WeakEntity<EditorView>>) -> Vec<AnyElement> {
    let draw = |(index, mark): (usize, &FrameChangeMark)| {
        let selector = format!("editor-change-mark-{index}");
        let named = selector.clone();
        let shape = div()
            .id(ElementId::Name(selector.into()))
            .debug_selector(move || named)
            .absolute()
            .left(px(geometry.change_mark_left))
            .top(px(mark.top))
            .w(px(geometry.change_mark_width))
            .h(px(mark.height));
        let Some(pressed) = view.filter(|_| !mark.is_file_changes).cloned() else {
            return shape.tooltip(TooltipView::builder(mark.description())).into_any_element();
        };
        let mark = *mark;
        shape
            .tooltip(TooltipView::builder(format!("{} (Alt+F8)", mark.description())))
            .on_mouse_down(MouseButton::Left, move |event, _, app| press(&pressed, mark, event, app))
            .into_any_element()
    };
    marks.iter().enumerate().map(draw).collect()
}

/// Does what the setting says for the press `event` on `mark` in `view`. It moves no caret (COMPARE-088). While no feature brings the command, the press is one
/// in the margin.
fn press(view: &WeakEntity<EditorView>, mark: FrameChangeMark, event: &MouseDownEvent, app: &mut App) {
    let opening = SettingsRegistry::get(app, &OPEN_FROM_MARGIN);
    if !opening.keeps(event.click_count) || !CommandDispatcher::is_implemented(app, PEEK_DIFFERENCE) {
        return;
    }
    app.stop_propagation();
    let Some(editor) = view.upgrade().filter(|_| opening.opens(event.click_count)) else { return };
    let pressed = editor.read(app);
    let Some(line) = pressed.line_of_mark(mark, event.position) else { return };
    let arguments = CommandArguments::default().with("path", pressed.file_path().to_string_lossy()).with("line", line.get().saturating_add(1).to_string());
    run_in_strip(PEEK_DIFFERENCE, &arguments, app);
}

impl EditorView {
    /// Returns the line that `mark` was `pressed` at in the window: the one there, or the one above lines that were removed, which is the first line for lines
    /// removed from the start.
    fn line_of_mark(&self, mark: FrameChangeMark, pressed: Point<Pixels>) -> Option<LineIndex> {
        let position = match mark.kind {
            ChangeMarkKind::Deleted => point(pressed.x, self.text_bounds.get()?.top() + px(mark.top)),
            ChangeMarkKind::Added | ChangeMarkKind::Changed => pressed,
        };
        self.line_at(position)
    }

    /// Returns the bar that runs on beside the comparison between the lines, when the line above it has a mark (COMPARE-087).
    pub(crate) fn mark_beside_comparison(&self, geometry: &EditorGeometry) -> Option<FrameChangeMark> {
        self.peeked_comparison()?;
        let (line, _) = self.embedded_place()?;
        let (kind, is_saved) = self.change_tracking.mark_since_commit(line)?;
        let room = self.drawn_room(geometry).filter(|place| place.is_in_view)?;
        Some(FrameChangeMark { kind, is_saved, is_file_changes: false, top: room.top, height: room.height })
    }
}
