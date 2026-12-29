//! What an open rename includes besides the uses of the name, the arrow that folds these check boxes away, and the keys that go around the box
//! (specs/editor/rename.md, RENAME-006 to RENAME-010, RENAME-024, RENAME-036 and RENAME-037): the [`RenameOptions`] type and its commands.

use std::rc::Rc;

use gpui::{App, Context, FocusHandle, Focusable as _, KeyDownEvent, Modifiers, Window};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter};
use rustide_language::{RenameOverloads, RenameTarget};
use rustide_user_interface::{CommandDispatcher, DialogKey, FileAccess, Setting, SettingsRegistry, TextByReader, move_focus};

use crate::{
    EditorView,
    rename::{INCLUDE_COMMENTS, INCLUDE_OVERLOADS, INCLUDE_STRINGS, RENAME_FILE, optional, switch},
    rename_box::{BEING_MADE, NONE_OPEN, run_later},
    rename_box_commands::{APPLY_RENAME, CANCEL_RENAME, editor_with_box},
    rename_change_preview::PREVIEW_RENAME,
    rename_type_file::TypeFileOption,
};

/// Changes check boxes.
const SET_RENAME_OPTIONS: CommandId = CommandId::new("edit.set-rename-options");

/// The arrow.
const TOGGLE_RENAME_OPTIONS: CommandId = CommandId::new("edit.toggle-rename-options");

/// The input of [`SET_RENAME_OPTIONS`].
const OPTION_PARAMETERS: &[CommandParameter] = &[
    optional(INCLUDE_OVERLOADS, "Whether the other methods with the same name are renamed too: true or false. It stays as it is when left out."),
    optional(INCLUDE_COMMENTS, "Whether the name is replaced in comments too: true or false. It stays as it is when left out."),
    optional(INCLUDE_STRINGS, "Whether the name is replaced in strings too: true or false. It stays as it is when left out."),
    optional(
        RENAME_FILE,
        "Whether the file of a type is renamed with it: true, which fails when the file cannot be, or false. It stays as it is when left out.",
    ),
];

/// Whether the next rename of a person begins with Include comments.
const KEPT_COMMENTS: Setting<bool> = Setting {
    name: "rename.include-comments",
    default: false,
    description: "Whether the box for a new name opens with Include comments, as it was left at the last rename.",
};

/// Whether the next rename of a person begins with Include strings.
const KEPT_STRINGS: Setting<bool> = Setting {
    name: "rename.include-strings",
    default: false,
    description: "Whether the box for a new name opens with Include strings, as it was left at the last rename.",
};

/// Whether the check boxes are shown at the next rename.
const KEPT_SHOWN: Setting<bool> = Setting {
    name: "rename.show-options",
    default: true,
    description: "Whether the box for a new name opens with its check boxes, or with these folded away.",
};

/// One of the check boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenameOption {
    /// Include overload(s) (RENAME-009).
    Overloads,
    /// Include comments.
    Comments,
    /// Include strings.
    Strings,
    /// Rename symbol's file (RENAME-021).
    File,
}

impl RenameOption {
    /// All of them, from the top to the bottom.
    const ALL: [Self; 4] = [Self::Overloads, Self::Comments, Self::Strings, Self::File];

    /// Returns what tests find it by.
    pub(crate) const fn selector(self) -> &'static str {
        match self {
            Self::Overloads => "rename-box-overloads",
            Self::Comments => "rename-box-comments",
            Self::Strings => "rename-box-strings",
            Self::File => "rename-box-file",
        }
    }

    /// Returns the argument of the commands that means it.
    const fn argument(self) -> &'static str {
        match self {
            Self::Overloads => INCLUDE_OVERLOADS,
            Self::Comments => INCLUDE_COMMENTS,
            Self::Strings => INCLUDE_STRINGS,
            Self::File => RENAME_FILE,
        }
    }

    /// Returns the setting that keeps it for the next rename, if it is kept.
    const fn kept(self) -> Option<&'static Setting<bool>> {
        match self {
            Self::Overloads | Self::File => None,
            Self::Comments => Some(&KEPT_COMMENTS),
            Self::Strings => Some(&KEPT_STRINGS),
        }
    }
}

/// What the keyboard can be at in the box besides the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenameControl {
    /// The arrow that folds the check boxes away.
    Arrow,
    /// A check box.
    Option(RenameOption),
}

/// What is chosen in the box besides the new name.
#[derive(Debug)]
pub(crate) struct RenameOptions {
    /// What is renamed, and which check boxes are on.
    target: RenameTarget,
    /// What the last answer said about overloads. It stays while the places are asked for again, so that the check box does not go away under the pointer.
    overloads: Option<RenameOverloads>,
    /// Whether the check boxes are shown.
    are_shown: bool,
    /// The focus of the arrow.
    arrow_focus: FocusHandle,
    /// The focus of each check box, in the order of [`RenameOption::ALL`].
    option_focus: [FocusHandle; 4],
    /// The check box about the file of a type.
    pub(crate) type_file: TypeFileOption,
}

impl RenameOptions {
    /// Creates the choices of a rename of `target`, folded away as the user left them, which takes the file of a type along if `is_file_wanted`.
    pub(crate) fn new(target: RenameTarget, is_file_wanted: bool, app: &App) -> Self {
        Self {
            target,
            overloads: None,
            are_shown: SettingsRegistry::get(app, &KEPT_SHOWN),
            arrow_focus: app.focus_handle(),
            option_focus: RenameOption::ALL.map(|_| app.focus_handle()),
            type_file: TypeFileOption::new(is_file_wanted),
        }
    }

    /// Returns what is renamed.
    pub(crate) const fn target(&self) -> RenameTarget {
        self.target
    }

    /// Returns whether the check boxes are shown.
    pub(crate) const fn are_shown(&self) -> bool {
        self.are_shown
    }

    /// Notes what an answer said about overloads.
    pub(crate) const fn note_overloads(&mut self, overloads: RenameOverloads) {
        self.overloads = Some(overloads);
    }

    /// Returns what stands beside the box of `option`.
    pub(crate) const fn label(&self, option: RenameOption) -> &'static str {
        match option {
            RenameOption::Overloads => "Include overload(s)",
            RenameOption::Comments => "Include comments",
            RenameOption::Strings => "Include strings",
            RenameOption::File => self.type_file.label(),
        }
    }

    /// Returns whether `option` is on.
    pub(crate) fn is_on(&self, option: RenameOption) -> bool {
        match option {
            RenameOption::Overloads => match self.overloads {
                Some(RenameOverloads::Always) => true,
                Some(RenameOverloads::None) => false,
                Some(RenameOverloads::Optional) | None => self.target.has_overloads,
            },
            RenameOption::Comments => self.target.has_comments,
            RenameOption::Strings => self.target.has_strings,
            RenameOption::File => self.type_file.is_on(),
        }
    }

    /// Checks that `option` can be changed.
    ///
    /// # Errors
    ///
    /// Returns why not: there are no overloads, they are always renamed, nothing is known about them yet, or the file cannot be renamed.
    pub(crate) fn check_changeable(&self, option: RenameOption) -> Result<(), TextByReader> {
        let failed = |message: &str| Err(TextByReader::new(message));
        match (option, self.overloads) {
            (RenameOption::Overloads, Some(RenameOverloads::None)) => failed("The name has no overloads."),
            (RenameOption::Overloads, Some(RenameOverloads::Always)) => failed("The name stands for all overloads here, so they are always renamed."),
            (RenameOption::Overloads, None) => failed("It is not known yet whether the name has overloads."),
            (RenameOption::Overloads, Some(RenameOverloads::Optional)) | (RenameOption::Comments | RenameOption::Strings, _) => Ok(()),
            (RenameOption::File, _) => self.type_file.check_changeable(),
        }
    }

    /// Checks that whoever has `access` can have `option` turned on, or off, as `is_on` says. The file of a type can always be left as it is.
    ///
    /// # Errors
    ///
    /// Returns why not.
    fn check_turn(&self, option: RenameOption, is_on: bool, access: &FileAccess) -> Result<(), TextByReader> {
        match option {
            RenameOption::File if is_on => self.type_file.check_can_be_on(access),
            RenameOption::File => Ok(()),
            RenameOption::Overloads | RenameOption::Comments | RenameOption::Strings => self.check_changeable(option),
        }
    }

    /// Returns the check boxes that are shown, from the top to the bottom.
    pub(crate) fn shown(&self) -> impl Iterator<Item = RenameOption> {
        let has_overloads = matches!(self.overloads, Some(RenameOverloads::Optional | RenameOverloads::Always));
        let (are_shown, has_file) = (self.are_shown, self.type_file.is_shown());
        RenameOption::ALL.into_iter().filter(move |option| {
            are_shown
                && match option {
                    RenameOption::Overloads => has_overloads,
                    RenameOption::Comments | RenameOption::Strings => true,
                    RenameOption::File => has_file,
                }
        })
    }

    /// Returns the focus of `control`.
    pub(crate) const fn focus_of(&self, control: RenameControl) -> &FocusHandle {
        let [overloads, comments, strings, file] = &self.option_focus;
        match control {
            RenameControl::Arrow => &self.arrow_focus,
            RenameControl::Option(RenameOption::Overloads) => overloads,
            RenameControl::Option(RenameOption::Comments) => comments,
            RenameControl::Option(RenameOption::Strings) => strings,
            RenameControl::Option(RenameOption::File) => file,
        }
    }

    /// Returns the focus of everything beside the field, also of what is not shown.
    pub(crate) fn all_focus(&self) -> impl Iterator<Item = &FocusHandle> {
        [&self.arrow_focus].into_iter().chain(&self.option_focus)
    }

    /// Returns what the keyboard can go to now, in the order in which Tab does.
    fn controls(&self) -> impl Iterator<Item = RenameControl> {
        let options = self.shown().filter(|option| self.check_changeable(*option).is_ok());
        [RenameControl::Arrow].into_iter().chain(options.map(RenameControl::Option))
    }

    /// Returns which of the controls that can be used has the focus `focused`.
    pub(crate) fn control_with(&self, focused: &FocusHandle) -> Option<RenameControl> {
        self.controls().find(|control| self.focus_of(*control) == focused)
    }

    /// Does what a click on `control` does, and what Space does while it has the keyboard, by the command for it.
    pub(crate) fn press(&self, control: RenameControl, app: &mut App) {
        match control {
            RenameControl::Arrow => run_later(TOGGLE_RENAME_OPTIONS, CommandArguments::default(), app),
            RenameControl::Option(option) => {
                let turned = if self.is_on(option) { "false" } else { "true" };
                run_later(SET_RENAME_OPTIONS, CommandArguments::default().with(option.argument(), turned), app);
            }
        }
    }

    /// Turns `option` on or off.
    const fn turn(&mut self, option: RenameOption, is_on: bool) {
        match option {
            RenameOption::Overloads => self.target.has_overloads = is_on,
            RenameOption::Comments => self.target.has_comments = is_on,
            RenameOption::Strings => self.target.has_strings = is_on,
            RenameOption::File => self.type_file.turn(is_on),
        }
    }
}

/// Registers the settings and the commands.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_rename_options(app: &mut App) -> Result<(), CommandError> {
    for setting in [&KEPT_COMMENTS, &KEPT_STRINGS, &KEPT_SHOWN] {
        SettingsRegistry::register(app, setting).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    }
    let set = |arguments: &CommandArguments, run_app: &mut App| {
        let editor = editor_with_box(run_app)?;
        let wanted = wanted_options(arguments)?;
        editor.update(run_app, |view, context| view.set_rename_options(&wanted, context))
    };
    let set_command = Command::new(SET_RENAME_OPTIONS, "Set Rename Options").with_parameters(OPTION_PARAMETERS).with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, set_command, Some(Rc::new(set)))?;
    let toggle = |_: &CommandArguments, run_app: &mut App| editor_with_box(run_app)?.update(run_app, EditorView::toggle_rename_options);
    let toggle_command = Command::new(TOGGLE_RENAME_OPTIONS, "Toggle Rename Options").with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, toggle_command, Some(Rc::new(toggle)))
}

/// Returns `target` with the check boxes as the person left them who opens a box, except those that `arguments` give (RENAME-008, RENAME-036).
pub(crate) fn with_kept_options(target: RenameTarget, arguments: &CommandArguments, app: &App) -> RenameTarget {
    let kept = |is_given: bool, option: RenameOption| match option.kept() {
        Some(setting) if arguments.get(option.argument()).is_none() => SettingsRegistry::get(app, setting),
        Some(_) | None => is_given,
    };
    RenameTarget { has_comments: kept(target.has_comments, RenameOption::Comments), has_strings: kept(target.has_strings, RenameOption::Strings), ..target }
}

/// Returns which check boxes `arguments` change, and to what.
///
/// # Errors
///
/// Returns that there are none, or that one is neither `true` nor `false`.
fn wanted_options(arguments: &CommandArguments) -> Result<Vec<(RenameOption, bool)>, String> {
    let given = RenameOption::ALL.into_iter().filter_map(|option| switch(arguments, option.argument()).map(|is_on| Some((option, is_on?))).transpose());
    let wanted: Vec<(RenameOption, bool)> = given.collect::<Result<_, _>>()?;
    if wanted.is_empty() {
        return Err(format!("Say which check box to change: {INCLUDE_OVERLOADS}, {INCLUDE_COMMENTS}, {INCLUDE_STRINGS} or {RENAME_FILE}."));
    }
    Ok(wanted)
}

impl EditorView {
    /// Changes the check boxes in `wanted` and asks for the places again if that changes them. What a person chooses is kept for the next rename (RENAME-036).
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: the document is closed to the agent that wants it, the rename is being made, or a check box cannot be changed.
    fn set_rename_options(&mut self, wanted: &[(RenameOption, bool)], context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        let is_being_made = self.is_rename_being_made();
        let Some(open) = self.rename_box.as_mut() else { return Err(NONE_OPEN.to_owned()) };
        if is_being_made {
            return Err(BEING_MADE.to_owned());
        }
        let access = FileAccess::now(context);
        let refusal = wanted.iter().find_map(|(option, is_on)| open.options.check_turn(*option, *is_on, &access).err());
        if let Some(reason) = refusal {
            return Err(CommandDispatcher::reason_by_reader(context, reason));
        }
        let before = open.options.target();
        for (option, is_on) in wanted {
            open.options.turn(*option, *is_on);
        }
        let is_changed = open.options.target() != before;
        if CommandDispatcher::origin(context) == CommandOrigin::User {
            for (setting, is_on) in wanted.iter().filter_map(|(option, is_on)| Some((option.kept()?, *is_on))) {
                SettingsRegistry::set(context, setting, is_on);
            }
        }
        if is_changed {
            self.ask_with_changed_options(context);
        }
        // A preview that is not open yet would show the rename as it was.
        self.give_up_rename_preview("Something else is to be renamed.", context);
        context.notify();
        Ok(())
    }

    /// Folds the check boxes away or shows them (RENAME-007).
    ///
    /// # Errors
    ///
    /// Returns that the document is closed to the agent that wants it, or that no rename is open.
    fn toggle_rename_options(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        let Some(open) = self.rename_box.as_mut() else { return Err(NONE_OPEN.to_owned()) };
        let are_shown = !open.options.are_shown;
        open.options.are_shown = are_shown;
        if CommandDispatcher::origin(context) == CommandOrigin::User {
            SettingsRegistry::set(context, &KEPT_SHOWN, are_shown);
        }
        context.notify();
        Ok(())
    }

    /// Does what a key means in the box: Tab and Shift+Tab go around it, and at the arrow and the check boxes Space, Enter and Esc work too (RENAME-010). The
    /// field has its other keys itself.
    pub(crate) fn press_rename_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_ref() else { return };
        // With another key than Shift, Enter means nothing here (RENAME-020).
        if event.keystroke.key == "enter" && event.keystroke.modifiers.modified() {
            if event.keystroke.modifiers == Modifiers::shift() {
                run_later(PREVIEW_RENAME, CommandArguments::default(), context);
            }
            context.stop_propagation();
            return;
        }
        let control = window.focused(context).and_then(|focused| open.options.control_with(&focused));
        match (DialogKey::of(event), control) {
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let others = open.options.controls().map(|other| open.options.focus_of(other).clone());
                let around: Vec<FocusHandle> = [open.field.focus_handle(context)].into_iter().chain(others).collect();
                move_focus(&around, direction == DialogKey::NextControl, window, context);
                context.notify();
            }
            (Some(DialogKey::Press), Some(pressed)) => open.options.press(pressed, context),
            (Some(DialogKey::Confirm), Some(_)) => run_later(APPLY_RENAME, CommandArguments::default(), context),
            (Some(DialogKey::GiveUp), Some(_)) => run_later(CANCEL_RENAME, CommandArguments::default(), context),
            (Some(DialogKey::Press | DialogKey::Confirm | DialogKey::GiveUp), None) | (None, _) => return,
        }
        context.stop_propagation();
    }
}
