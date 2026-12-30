//! The [`ExpressionBox`] type: a text box for an expression with its completion list (VARIABLES-137).

use std::{fmt, ops::Range};

use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Context, Entity, Focusable as _, IntoElement, Point, Render, Styled as _, Subscription, WeakEntity,
    Window, canvas,
};
use rustide_commands::{CommandArguments, CommandId, ReadingNeeds};
use rustide_editor_view::{CompletedInput, CompletedWordPlace, CurrentCall, InputCompletion, PlaceInDocument};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DebugService, READ_PROGRAM_OUTPUT, TextField, dialog_text_field_style};

use crate::{quick_watch_commands, row_box, variables_service::VariablesService, variables_window_kind::VariablesWindowKind, watch_commands::APPLY_EDIT};

/// The key context of the view around such a box while that has the keyboard, where the shortcuts that ask for a list work.
pub(crate) const BOX_KEY_CONTEXT: &str = "ExpressionBox";

/// The key contexts of that view while the list is open: [`BOX_KEY_CONTEXT`] with [`rustide_editor_view::HOSTED_LIST_KEY_CONTEXT`].
const OPEN_LIST_KEY_CONTEXT: &str = "ExpressionBox HostedCompletionList";

/// Closes the open completion list: the command of the editor's list.
const CLOSE_LIST: CommandId = CommandId::new("completion.close");

/// What the step is called that takes a row of the list.
const COMPLETION: &str = "Completion";

/// A text box in which a person types an expression of a watch: that of the name in a row of a Watch, or the one of the dialog Quick Watch. It has the
/// completion list of the editor while a person types in it, and draws the list over everything else in the window. The box itself is drawn by the view that it
/// is in.
pub(crate) struct ExpressionBox {
    /// The text.
    field: Entity<TextField>,
    /// The window that the box is in.
    kind: VariablesWindowKind,
    /// Knows where the program is paused.
    service: WeakEntity<VariablesService>,
    /// The completion list.
    completion: InputCompletion,
    /// The text and what was selected of it when the list was last made to follow them.
    followed: (String, Range<usize>),
    /// The call that the program was paused in when the session told of it last.
    call: Option<CurrentCall>,
    /// The subscriptions to the text and the session.
    _subscriptions: [Subscription; 2],
}

impl fmt::Debug for ExpressionBox {
    /// Leaves the text out, because it is kept from AI agents (DEBUGRUN-082).
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ExpressionBox").field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl ExpressionBox {
    /// Creates the box of the window `kind` of `service` with `text` in it, selected if `is_selected` says so, or else with the caret behind it.
    pub(crate) fn new(
        kind: VariablesWindowKind,
        service: WeakEntity<VariablesService>,
        text: &str,
        is_selected: bool,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let (style, typed_into) = (dialog_text_field_style(context), context.weak_entity());
        let field = context.new(|field_context| {
            let mut field = TextField::new(text, style, field_context).keeping_focus().typing_through(move |typed, app| {
                let outcome = typed_into.update(app, |this, typing_context| this.type_text(typed, typing_context));
                tracing::trace!(?outcome, "typed in the box of an expression");
            });
            field.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
            if is_selected {
                field.select_all(field_context);
            }
            field
        });
        let debugger = DebugService::global(context);
        let subscriptions = [
            context.observe(&field, |this, _, observer_context| this.follow_field(observer_context)),
            context.observe(&debugger, |this, session, observer_context| {
                let call = CurrentCall::of(session.read(observer_context));
                if this.call != call {
                    this.call = call;
                    this.close_completion(observer_context);
                }
            }),
        ];
        let call = CurrentCall::of(debugger.read(context));
        let followed = (field.read(context).text().to_owned(), field.read(context).selection());
        Self { field, kind, service, completion: InputCompletion::default(), followed, call, _subscriptions: subscriptions }
    }

    /// Returns the text field.
    pub(crate) const fn field(&self) -> &Entity<TextField> {
        &self.field
    }

    /// Returns whether the commands of the list have something to act on: a list that is open or awaited.
    pub(crate) const fn has_list(&self) -> bool {
        self.completion.is_open() || self.completion.is_awaited()
    }

    /// Returns the key contexts of the view around the box while that has the keyboard.
    pub(crate) const fn key_contexts(&self) -> &'static str {
        if self.completion.is_open() { OPEN_LIST_KEY_CONTEXT } else { BOX_KEY_CONTEXT }
    }

    /// Follows the text and its caret after anything else than typing and taking a row: the arrow keys and deleting keep the list on the word, and every other
    /// change of the text closes it.
    fn follow_field(&mut self, context: &mut Context<'_, Self>) {
        let field = self.field.read(context);
        let has_same_text = field.text() == self.followed.0;
        if has_same_text && field.selection() == self.followed.1 {
            return;
        }
        let was_shortened = field.was_shortened();
        self.note_field(context);
        if has_same_text {
            self.follow_word(context);
        } else if was_shortened {
            self.after_deleting(context);
        } else {
            self.close_completion(context);
        }
    }

    /// Notes that the list follows the text as it is now.
    fn note_field(&mut self, app: &App) {
        let field = self.field.read(app);
        if field.text() != self.followed.0 {
            field.text().clone_into(&mut self.followed.0);
        }
        self.followed.1 = field.selection();
    }

    /// Returns the open list at its word beside the box, or `None` while none is open or the box was not drawn yet.
    fn render_list(&self, window: &Window, app: &App) -> Option<AnyElement> {
        let (list, word) = self.open_completion_list(app)?;
        let place = self.field.read(app).place_of(word.start, window)?;
        let area_bottom = window.viewport_size().height;
        let place = CompletedWordPlace { left: place.left(), line_top: place.top(), line_bottom: place.bottom(), area_bottom, area_sides: None, scale: 1.0 };
        Some(list.render(place, &ActiveTheme::of(app), window, app))
    }
}

impl Render for ExpressionBox {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let focus = self.field.focus_handle(context);
        self.follow_keyboard_loss(&focus, window, context);
        let shown = context.entity();
        // Where the word is depends on how far the text is scrolled, which is known once the box is laid out. The view with the box draws that before this.
        canvas(
            move |_, list_window, app| {
                let mut list = shown.read(app).render_list(list_window, app)?;
                list.prepaint_as_root(Point::default(), AvailableSpace::min_size(), list_window, app);
                Some(list)
            },
            |_, list, list_window, app| {
                if let Some(mut drawn) = list {
                    drawn.paint(list_window, app);
                }
            },
        )
        .absolute()
        .size_0()
    }
}

impl CompletedInput for ExpressionBox {
    const CARET_ELSEWHERE: &'static str = "Nothing may be selected in the text box of the expression.";

    fn completion(&self) -> &InputCompletion {
        &self.completion
    }

    fn completion_mut(&mut self) -> &mut InputCompletion {
        &mut self.completion
    }

    fn line_at_caret<'text>(&'text self, app: &'text App) -> Option<(&'text str, usize)> {
        let field = self.field.read(app);
        let selection = field.selection();
        selection.is_empty().then(|| (field.text(), selection.end))
    }

    /// Returns where the expression begins: white space in front of it is no part of it.
    fn input_start(line: &str) -> usize {
        line.len().saturating_sub(line.trim_start().len())
    }

    fn place_of_input(&self, app: &App) -> Result<PlaceInDocument, String> {
        self.service.upgrade().ok_or_else(|| "The windows with variables are gone.".to_owned())?.read(app).place_of_pause(app)
    }

    fn insert_typed(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.field.update(context, |field, field_context| field.type_text(text, field_context));
        self.note_field(context);
        Ok(())
    }

    fn replace_word(&mut self, word: Range<usize>, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.field.update(context, |field, field_context| field.replace_range(word, text, COMPLETION, field_context));
        self.note_field(context);
        Ok(())
    }

    fn apply_input(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let kind = self.kind;
        if kind == VariablesWindowKind::QuickWatch {
            context.defer(|app| quick_watch_commands::run(quick_watch_commands::EVALUATE, &CommandArguments::default(), app));
        } else {
            context.defer(move |app| row_box::run_in_window(APPLY_EDIT, kind, app));
        }
        Ok(())
    }
}

/// Gives up the list that `expression` awaits, as Esc does, and returns whether it awaits one: Esc does nothing else then. While a list is open, its own
/// command has the key before this. The command runs after the current update.
pub(crate) fn give_up_awaited_list(expression: &Entity<ExpressionBox>, app: &mut App) -> bool {
    let is_awaited = expression.read(app).completion.is_awaited();
    if is_awaited {
        app.defer(|deferred_app| {
            let outcome = CommandDispatcher::run(CLOSE_LIST, &CommandArguments::default(), deferred_app);
            tracing::debug!(?outcome, "the completion list of an expression was given up");
        });
    }
    is_awaited
}
