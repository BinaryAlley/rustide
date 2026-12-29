//! The box about the parameters of the call at the caret (specs/editor/parameter-info.md): when the language service is asked for it, which overload and which
//! parameter it shows, and when it goes.
//!
//! Nothing here waits on the language service (AGENTS.md rule 24): the request runs in a task that the editor keeps, and dropping the task cancels it. Which
//! argument the caret stands in comes from the text itself, so that the bold parameter follows each key at once (PARAMINFO-012).

use std::{cell::Cell, mem, rc::Rc};

use gpui::{App, Bounds, Context, Pixels, Task};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_editor::ArgumentPlace;
use rustide_language::{CallInformation, CallOverload, CallParameter, DescriptionPart, LanguageServiceError};
use rustide_text::{Bias, ByteOffset, TextVersion};
use rustide_user_interface::{
    CommandDispatcher, DocumentVisibility, GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry,
    register_options_page,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    call_overloads::{current_parameter, overload_for},
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_view::report,
};

/// Whether the box opens while the arguments are typed (PARAMINFO-004, OPTCSHARP-001).
const SHOW_WHILE_TYPING: Setting<bool> = Setting {
    name: "parameter-info.show-while-typing",
    default: true,
    description: "Whether a box tells what a call expects while its arguments are typed. The command Parameter Info opens the box also while this is off.",
};

/// The page of the options window with that setting.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.c-sharp.general",
    name: "General",
    parent: Some("text-editor.c-sharp"),
    place: Some(GroupPlace::new(100)),
    search_words: &["parameter", "completion", "members"],
};

/// The key context that the text has beside its own while the box is open. Its keys come before those of the text.
pub(crate) const OPEN_PARAMETER_INFO_KEY_CONTEXT: &str = "ParameterInfo";

/// The key contexts while the box has several overloads, between which Up and Down change (PARAMINFO-008).
pub(crate) const OVERLOADS_KEY_CONTEXT: &str = "ParameterInfo ParameterOverloads";

/// The one of them that the keys for the overloads are bound by.
const OVERLOAD_KEYS: &str = "ParameterOverloads";

/// The command that shows the next overload.
pub(crate) const NEXT_OVERLOAD: CommandId = CommandId::new("parameter-info.next-overload");

/// The command that shows the previous overload.
pub(crate) const PREVIOUS_OVERLOAD: CommandId = CommandId::new("parameter-info.previous-overload");

/// Why a command on the box did nothing (AGENTS.md rule 30).
const NO_BOX: &str = "No box about parameters is open.";

/// Of how many calls around the caret the overload that the user has chosen is remembered.
const MAXIMUM_CHOICES: usize = 32;

/// The box about the parameters of an editor and the request for it.
#[derive(Default)]
pub(crate) struct ParameterInfo {
    /// The call that the box shows.
    shown: Option<ShownCall>,
    /// The request under way; dropping it cancels it.
    pending: Option<PendingCall>,
    /// The overloads that the user has chosen in calls around the shown one, which comes back when the inner call is closed (PARAMINFO-010).
    choices: Vec<ChosenOverload>,
    /// Where the box was drawn last, which the completion list makes way for (PARAMINFO-011).
    pub(crate) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl ParameterInfo {
    /// Returns the key contexts of the box, or `None` while it is not open.
    pub(crate) fn key_context(&self) -> Option<&'static str> {
        let shown = self.shown.as_ref()?;
        Some(if shown.call.overloads.len() > 1 { OVERLOADS_KEY_CONTEXT } else { OPEN_PARAMETER_INFO_KEY_CONTEXT })
    }

    /// Returns the call that the box shows.
    pub(crate) const fn shown(&self) -> Option<&ShownCall> {
        self.shown.as_ref()
    }

    /// Returns whether the box is open or on its way.
    pub(crate) const fn is_wanted(&self) -> bool {
        self.shown.is_some() || self.pending.is_some()
    }

    /// Remembers that the user has chosen the overload of `shown`, when that is so, before another call takes its place.
    fn remember_choice(&mut self, shown: &ShownCall) {
        if shown.is_chosen {
            if self.choices.len() >= MAXIMUM_CHOICES {
                self.choices.remove(0);
            }
            self.choices.push(ChosenOverload { open: shown.call.open, version: shown.version, overload: shown.overload });
        }
    }
}

/// The call that the box shows, brought up to the text and the caret as they are.
pub(crate) struct ShownCall {
    /// The call, its places in the text at `version`.
    call: CallInformation,
    /// The version of the text.
    version: TextVersion,
    /// Where the caret is in it.
    caret: ByteOffset,
    /// Which argument that is in.
    place: ArgumentPlace,
    /// The index of the overload that is shown.
    overload: usize,
    /// Whether the user has chosen it.
    is_chosen: bool,
}

impl ShownCall {
    /// Returns where the called expression begins.
    pub(crate) const fn start(&self) -> ByteOffset {
        self.call.start
    }

    /// Returns the shown overload, with its number from 1 and how many there are.
    pub(crate) fn overload(&self) -> Option<(&CallOverload, usize, usize)> {
        Some((self.call.overloads.get(self.overload)?, self.overload.saturating_add(1), self.call.overloads.len()))
    }

    /// Returns the index of the parameter that the caret is in the argument of.
    pub(crate) fn current_parameter(&self) -> Option<usize> {
        current_parameter(self.call.overloads.get(self.overload)?, self.call.is_attribute, &self.place)
    }
}

/// An overload that the user has chosen in a call.
struct ChosenOverload {
    /// Where the bracket of the call opens in the text at `version`.
    open: ByteOffset,
    /// The version of the text.
    version: TextVersion,
    /// The index of the overload.
    overload: usize,
}

/// A request about the call at the caret.
struct PendingCall {
    /// The version of the text that was asked about.
    version: TextVersion,
    /// Where a bracket was typed, which may be that of the call.
    typed_bracket: Option<TypedBracket>,
    /// Whether the user ran the command, who is told when there is no box.
    is_for_command: bool,
    /// Waits for the answer.
    _task: Task<()>,
}

/// A bracket that was typed.
#[derive(Clone, Copy)]
struct TypedBracket {
    /// Where it is.
    place: ByteOffset,
    /// Whether only the call of this bracket is wanted: it is often no call, and no box was open (PARAMINFO-015).
    is_only: bool,
}

/// Registers the commands of the box, its setting, and the page of the options window with that.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_parameter_info(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(CommandId::new("edit.parameter-info"), "Parameter Info")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut("Ctrl+K, P")
        .with_more_shortcuts(&["Ctrl+Shift+Space"])
        .with_shortcut_context(KEY_CONTEXT);
    CommandDispatcher::set_enablement(app, open.id, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
    register_box_command(app, open, EditorView::open_parameter_info)?;
    let close = Command::new(CommandId::new("parameter-info.close"), "Close Parameter Info")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut("Esc")
        .with_shortcut_context(OPEN_PARAMETER_INFO_KEY_CONTEXT);
    register_box_command(app, close, |view, context| {
        let was_open = view.parameter_info.shown.is_some();
        view.close_parameter_info(context);
        if was_open { Ok(()) } else { Err(NO_BOX.to_owned()) }
    })?;
    let next = Command::new(NEXT_OVERLOAD, "Next Overload").with_parameters(PATH_PARAMETERS).with_shortcut("Down Arrow").with_shortcut_context(OVERLOAD_KEYS);
    register_box_command(app, next, |view, context| view.change_overload(1, context))?;
    let previous =
        Command::new(PREVIOUS_OVERLOAD, "Previous Overload").with_parameters(PATH_PARAMETERS).with_shortcut("Up Arrow").with_shortcut_context(OVERLOAD_KEYS);
    // One less than all of them on is one back.
    register_box_command(app, previous, |view, context| view.change_overload(view.overload_count().saturating_sub(1), context))?;
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &SHOW_WHILE_TYPING).map_err(duplicate)?;
    let settings = OptionsItem::Group {
        heading: Some(OptionsHeading::Text("Statement completion")),
        items: vec![
            OptionsItem::Setting(OptionsSetting::planned("Auto list members")),
            OptionsItem::Setting(OptionsSetting::planned("Hide advanced members")),
            OptionsItem::Setting(OptionsSetting::check_box(&SHOW_WHILE_TYPING, "Parameter information").harmless_for_agents()),
        ],
    };
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents: vec![settings] }).map_err(|_| duplicate(GENERAL_PAGE.id))
}

/// Registers `command`, which does `run` in the editor that it is for.
fn register_box_command(
    app: &mut App,
    command: Command,
    run: impl Fn(&mut EditorView, &mut Context<'_, EditorView>) -> Result<(), String> + Copy + 'static,
) -> Result<(), CommandError> {
    CommandDispatcher::register(app, command, Some(Rc::new(move |arguments, run_app| target_editor(arguments.get("path"), run_app)?.update(run_app, run))))
}

/// Returns whether `character`, when it is typed, can begin a call or its next argument (PARAMINFO-001).
const fn opens_box(character: char) -> bool {
    matches!(character, '(' | ',' | '[' | '<')
}

impl EditorView {
    /// Opens the box for the call around the caret as soon as the language service has answered (PARAMINFO-002).
    fn open_parameter_info(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.model_mut()?;
        self.ask_for_call(None, true, context)
    }

    /// Follows the typed `character`: asks for the call that it may have begun, or for the one around that which it may have ended (PARAMINFO-001,
    /// PARAMINFO-010). `was_wanted` says whether a box was open or on its way before.
    pub(crate) fn ask_after_typing(&mut self, character: char, was_wanted: bool, context: &mut Context<'_, Self>) {
        let asked = if opens_box(character) && SettingsRegistry::get(context, &SHOW_WHILE_TYPING) {
            self.ask_for_call(Some(character), false, context)
        } else if matches!(character, ')' | ']' | '>') && was_wanted && self.parameter_info.shown.is_none() {
            self.ask_for_call(None, false, context)
        } else {
            return;
        };
        if let Err(message) = asked {
            tracing::debug!(%message, "no parameters were asked for");
        }
    }

    /// Asks again after the edits of an item that the typed `character` had committed, since the call could not be known before them.
    pub(crate) fn ask_after_commit(&mut self, character: char, context: &mut Context<'_, Self>) {
        if opens_box(character)
            && self.parameter_info.shown.is_none()
            && SettingsRegistry::get(context, &SHOW_WHILE_TYPING)
            && let Err(message) = self.ask_for_call(None, false, context)
        {
            tracing::debug!(%message, "no parameters were asked for after the edits of an item");
        }
    }

    /// Asks the language service about the call around the main caret, dropping the request before. The box that is open stays until the answer is there.
    fn ask_for_call(&mut self, typed: Option<char>, is_for_command: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.visibility() != DocumentVisibility::Shown {
            return Err("The document is not in view.".to_owned());
        }
        let model = self.model().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let (snapshot, caret) = (model.snapshot(), model.selection().head);
        let path = self.file_path().display().to_string();
        let was_open = self.parameter_info.shown.is_some();
        let document = self.language_document().ok_or_else(|| format!("No language service describes the calls in {path}."))?;
        let request = document.describe_call(&snapshot, caret, typed);
        let task = context.spawn(async move |view, task_context| {
            let answer = request.await;
            if let Err(error) = view.update(task_context, |this, view_context| this.take_call(answer, view_context)) {
                tracing::debug!(%error, "an editor closed before its parameters arrived");
            }
        });
        let typed_bracket = typed
            .filter(|character| *character != ',')
            .map(|character| TypedBracket { place: ByteOffset::new(caret.get().saturating_sub(character.len_utf8())), is_only: character != '(' && !was_open });
        self.parameter_info.pending = Some(PendingCall { version: snapshot.version(), typed_bracket, is_for_command, _task: task });
        Ok(())
    }

    /// Shows the call that the language service has described, brought to the text as it is now, or drops it when the caret has left its brackets
    /// (PARAMINFO-012). Without a call the box that is open stays, as long as the caret is in its brackets.
    fn take_call(&mut self, answer: Result<Option<CallInformation>, LanguageServiceError>, context: &mut Context<'_, Self>) {
        let Some(pending) = self.parameter_info.pending.take() else { return };
        self.follow_parameter_info(context);
        let message = match answer {
            Ok(Some(call)) if !call.overloads.is_empty() => {
                let is_wanted = pending.typed_bracket.is_none_or(|typed| !typed.is_only || typed.place == call.open);
                if is_wanted && let Some(placed) = self.placed_call(call, pending.version) {
                    self.show_call(placed, context);
                    return;
                }
                "The caret has left the call.".to_owned()
            }
            Ok(_) => "There is no call around the caret whose parameters are known.".to_owned(),
            Err(error) => error.to_string(),
        };
        if pending.is_for_command {
            report(context, message);
        } else {
            tracing::debug!(%message, "no box about parameters was opened");
        }
    }

    /// Returns `call`, whose places are in the text at `version`, with its places in the text as it is and the argument that the caret is in, or `None` when
    /// the caret is not in its brackets.
    fn placed_call(&self, mut call: CallInformation, version: TextVersion) -> Option<ShownCall> {
        let model = self.model()?;
        let (snapshot, caret) = (model.snapshot(), model.selection().head);
        call.start = model.map_offset(call.start, version, Bias::Left).ok()?;
        call.open = model.map_offset(call.open, version, Bias::Right).ok()?;
        let place = self.structure_provider.as_ref()?.argument_place(&snapshot, call.open, caret)?;
        Some(ShownCall { call, version: snapshot.version(), caret, place, overload: 0, is_chosen: false })
    }

    /// Shows `placed`, with the overload that the user has chosen in it, the one that was shown before, the one that a finished call calls, or the first,
    /// unless that cannot take the arguments (PARAMINFO-009).
    fn show_call(&mut self, mut placed: ShownCall, context: &mut Context<'_, Self>) {
        let previous = self.parameter_info.shown.take();
        let same = previous.as_ref().filter(|shown| shown.call.open == placed.call.open && shown.call.overloads.len() == placed.call.overloads.len());
        let (wanted, is_chosen) = if let Some(shown) = same {
            (shown.overload, shown.is_chosen)
        } else {
            if let Some(shown) = &previous {
                self.parameter_info.remember_choice(shown);
            }
            self.take_choice(placed.call.open).map_or_else(|| (placed.call.called.unwrap_or_default(), false), |chosen| (chosen, true))
        };
        placed.overload = overload_for(&placed.call, &placed.place, wanted);
        placed.is_chosen = is_chosen && placed.overload == wanted;
        self.parameter_info.shown = Some(placed);
        context.notify();
    }

    /// Takes the overload that the user has chosen in the call whose bracket opens at `open` from what is remembered, and forgets those of brackets that are
    /// gone.
    fn take_choice(&mut self, open: ByteOffset) -> Option<usize> {
        let mut choices = mem::take(&mut self.parameter_info.choices);
        let model = self.model()?;
        let place_of = |choice: &ChosenOverload| model.map_offset(choice.open, choice.version, Bias::Right).ok();
        choices.retain(|choice| place_of(choice).is_some());
        let found = choices.iter().position(|choice| place_of(choice) == Some(open));
        let chosen = found.map(|index| choices.remove(index).overload);
        self.parameter_info.choices = choices;
        chosen
    }

    /// Brings the box to the text and the caret as they are now: the argument, and the overload when that cannot take the arguments any more. The box goes when
    /// the caret has left the brackets or is out of view (PARAMINFO-003), and a request goes when the caret has left the bracket it was made for.
    pub(crate) fn follow_parameter_info(&mut self, context: &mut Context<'_, Self>) {
        if self.is_pending_call_left() {
            self.parameter_info.pending = None;
        }
        let Some(shown) = self.parameter_info.shown.take() else { return };
        let is_in_view = self.visibility() == DocumentVisibility::Shown && self.is_caret_row_in_view();
        if is_in_view && self.model().is_some_and(|model| model.version() == shown.version && model.selection().head == shown.caret) {
            self.parameter_info.shown = Some(shown);
            return;
        }
        let (overload, is_chosen) = (shown.overload, shown.is_chosen);
        self.parameter_info.shown = self.placed_call(shown.call, shown.version).filter(|_| is_in_view).map(|mut placed| {
            placed.overload = overload_for(&placed.call, &placed.place, overload);
            placed.is_chosen = is_chosen && placed.overload == overload;
            placed
        });
        context.notify();
    }

    /// Returns whether the caret has left the bracket that was typed for the request under way, whose answer nobody needs then.
    fn is_pending_call_left(&self) -> bool {
        let Some((typed, version)) = self.parameter_info.pending.as_ref().and_then(|pending| Some((pending.typed_bracket?, pending.version))) else {
            return false;
        };
        let is_in_it = || {
            let model = self.model()?;
            let open = model.map_offset(typed.place, version, Bias::Right).ok()?;
            self.structure_provider.as_ref()?.argument_place(&model.snapshot(), open, model.selection().head)
        };
        is_in_it().is_none()
    }

    /// Takes the box and the request for it away, with what the user has chosen in it.
    pub(crate) fn close_parameter_info(&mut self, context: &mut Context<'_, Self>) {
        let was_open = self.parameter_info.shown.take().is_some();
        self.parameter_info.pending = None;
        self.parameter_info.choices.clear();
        if was_open {
            context.notify();
        }
    }

    /// Returns how many overloads the box has, or 0 while none is open.
    fn overload_count(&self) -> usize {
        self.parameter_info.shown.as_ref().map_or(0, |shown| shown.call.overloads.len())
    }

    /// Shows the overload `step` further on, around at the end (PARAMINFO-008).
    ///
    /// # Errors
    ///
    /// Returns why there is no other one: no box is open, or the call has a single overload.
    fn change_overload(&mut self, step: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.parameter_info.shown.as_mut().ok_or_else(|| NO_BOX.to_owned())?;
        let count = shown.call.overloads.len();
        if count < 2 {
            return Err("The call has a single overload.".to_owned());
        }
        shown.overload = shown.overload.saturating_add(step).checked_rem(count).unwrap_or_default();
        shown.is_chosen = true;
        context.notify();
        Ok(())
    }

    /// Returns what automation shows of the box, `null` while none is open (PARAMINFO-013).
    pub(crate) fn parameter_info_state(&self) -> Value {
        let Some(shown) = self.parameter_info.shown.as_ref() else { return Value::Null };
        json!({
            "start": shown.call.start.get(),
            "open": shown.call.open.get(),
            "shownOverload": shown.overload,
            "currentParameter": shown.current_parameter(),
            "overloads": shown.call.overloads.iter().map(overload_state).collect::<Vec<_>>(),
        })
    }
}

/// Returns `overload` as automation shows it.
fn overload_state(overload: &CallOverload) -> Value {
    let parameter_state =
        |parameter: &CallParameter| json!({ "name": parameter.name, "text": text_of(&parameter.parts), "documentation": text_of(&parameter.documentation) });
    let parameters = overload.parameters.iter().map(|parameter| text_of(&parameter.parts)).collect::<Vec<_>>().join(", ");
    json!({
        "signature": format!("{}{parameters}{}", text_of(&overload.before_parameters), text_of(&overload.after_parameters)),
        "parameters": overload.parameters.iter().map(parameter_state).collect::<Vec<_>>(),
        "documentation": text_of(&overload.documentation),
    })
}

/// Returns the text of `parts`.
fn text_of(parts: &[DescriptionPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}
