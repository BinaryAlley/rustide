//! The value of the name under the pointer or at the caret, which a feature provides with [`PointedValues`], in the box that tells what a name means
//! (VARIABLES-041, VARIABLES-100). When it opens and closes is up to [`crate::symbol_information`].

use std::{mem, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, AsyncApp, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Size, Styled as _, Task, Window,
    div, px, size,
};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, PermissionNeed};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, PointedText, PointedValue, PointedValueSize, PointedValues, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, ValueEnding, ValueRequester, to_color,
    to_pixels,
};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, target_editor},
};

/// What an agent needs for the value at the caret: it tells what the program holds, and can run properties of it (VARIABLES-103).
const RUNS_AND_READS_PROGRAM: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]);

/// Registers the command that shows the value of the name at the caret.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_show_value(app: &mut App) -> Result<(), CommandError> {
    let show = Command::new(CommandId::new("debug.show-value"), "Show Value")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut_context(KEY_CONTEXT)
        .with_agent_access(RUNS_AND_READS_PROGRAM);
    CommandDispatcher::set_enablement(app, show.id, Rc::new(|enabled_app| PointedValues::are_there(enabled_app) && target_editor(None, enabled_app).is_ok()));
    CommandDispatcher::register(
        app,
        show,
        Some(Rc::new(|arguments, run_app| target_editor(arguments.get("path"), run_app)?.update(run_app, EditorView::open_value))),
    )
}

/// Asks the feature with the values for the one at `text`.
pub(crate) async fn find_value(text: PointedText, task_context: &mut AsyncApp) -> Option<PointedValue> {
    let finding: Option<Task<Option<PointedValue>>> = task_context.update(|app| {
        let values = PointedValues::of(app)?;
        Some((values.find)(text, app))
    });
    finding?.await
}

impl EditorView {
    /// Returns what the feature with the values is to be asked for `position`, or `None` when it has none now or the text has no structure that is known.
    pub(crate) fn pointed_text(&self, position: ByteOffset, requester: ValueRequester, app: &App) -> Option<PointedText> {
        if !PointedValues::are_there(app) {
            return None;
        }
        let (snapshot, provider) = (self.model()?.snapshot(), Arc::clone(self.structure_provider.as_ref()?));
        Some(PointedText { path: self.file_path().to_path_buf(), snapshot, position, provider, requester })
    }

    /// Puts `value` into the box when it is about the name at `position`, and returns what ends when it is out of date.
    pub(crate) fn show_value(&mut self, mut value: PointedValue, position: ByteOffset, context: &mut Context<'_, Self>) -> Option<Task<ValueEnding>> {
        let length = self.model()?.snapshot().length();
        let Range { start, end } = value.range;
        if start > position || position > end || end > length {
            tracing::warn!("a feature gave the value of another place than the one asked about");
            return None;
        }
        let until = mem::replace(&mut value.until, Task::ready(ValueEnding::OutOfDate));
        self.information.value = Some(value);
        context.notify();
        Some(until)
    }

    /// Takes the value out of the box, so that what the name means can come in its place.
    pub(crate) fn withdraw_value(&mut self, context: &mut Context<'_, Self>) {
        self.information.value = None;
        self.information.bounds.set(None);
        context.notify();
    }

    /// Returns whether the box shows a value and `place` is in it, where a press is for the box.
    pub(crate) fn is_in_value(&self, place: Point<Pixels>) -> bool {
        self.information.value.is_some() && self.information.bounds.get().is_some_and(|drawn| drawn.contains(&place))
    }

    /// Returns whether the box shows a value that stays when the pointer goes elsewhere (OPTDEBUG-032).
    pub(crate) fn keeps_value_open(&self, app: &App) -> bool {
        self.information.value.as_ref().is_some_and(|value| (value.stays_open)(app))
    }
}

/// Returns the box with the view of a value in it, in at most `largest`: the view as large as `view_size` says, with the border of the box around it.
pub(crate) fn value_box(
    (view, view_size): (AnyView, &PointedValueSize),
    largest: Size<Pixels>,
    theme: &Theme,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    let border = to_pixels(theme.metrics.completion_border_width);
    let borders = size(border, border) + size(border, border);
    let inner = size((largest.width - borders.width).max(px(0.0)), (largest.height - borders.height).max(px(0.0)));
    let wanted = view_size(inner, window, app).min(&inner);
    // The box takes the pointer from the editor beneath it, so that resting in it asks for no other name.
    div()
        .debug_selector(|| "pointed-value".to_owned())
        .occlude()
        .w(wanted.width + borders.width)
        .h(wanted.height + borders.height)
        .overflow_hidden()
        .border(border)
        .border_color(to_color(theme.colors.completion_description_border))
        .bg(to_color(theme.colors.completion_description_fill))
        .text_color(to_color(theme.colors.completion_description_text))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .child(view)
        .into_any_element()
}
