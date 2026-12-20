//! The [`FindControl`] type.

use gpui::{App, FocusHandle};
use rustide_commands::CommandId;
use rustide_user_interface::ExpressionTarget;

use crate::{
    chosen_part::ChosenPart,
    find_choice::FindChoice,
    find_commands::{FIND_ALL, REPLACE_ALL, REPLACE_NEXT, STOP},
    find_page::FindPage,
    find_window::FIRST_BUTTONS,
    window_commands::CHOOSE_FOLDERS,
};

/// A control of the window "Find and Replace", which can have the focus (FINDFILES-079).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FindControl {
    /// The name of a page, which chooses it.
    Page(FindPage),
    /// What changes a choice.
    Choice(FindChoice),
    /// The round button that chooses a part of the document (FINDFILES-087).
    Part(ChosenPart),
    /// The button "(a)+" beside a box, which opens the list of expressions for it (FINDFILES-016).
    Expressions(ExpressionTarget),
    /// The button that runs a command.
    Button(CommandId),
}

/// The focus handles of the controls that are no boxes with a text, which have their own.
#[derive(Debug)]
pub(crate) struct ControlFocus {
    /// Each control with its handle.
    handles: Vec<(FindControl, FocusHandle)>,
}

impl FindControl {
    /// Returns what states call the control: the name of the page, the choice or the list, or the command of the button.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Page(page) => page.name(),
            Self::Choice(choice) => choice.name(),
            Self::Part(part) => part.name(),
            Self::Expressions(ExpressionTarget::Text) => "textExpressions",
            Self::Expressions(ExpressionTarget::NewText) => "newTextExpressions",
            Self::Button(command) => command.as_str(),
        }
    }

    /// Returns the control whose focus this one has: the button that stops a replacement stands in the place of the one that starts it, so the focus stays when
    /// one becomes the other.
    fn in_whose_place(self) -> Self {
        if self == Self::Button(STOP) { Self::Button(REPLACE_ALL) } else { self }
    }
}

impl ControlFocus {
    /// Creates a handle for each control.
    pub(crate) fn new(app: &App) -> Self {
        let buttons = FIRST_BUTTONS.map(|(command, _)| command).into_iter().chain([FIND_ALL, REPLACE_NEXT, REPLACE_ALL, CHOOSE_FOLDERS]);
        let choices = FindPage::ALL.map(FindControl::Page).into_iter().chain(FindChoice::ALL.map(FindControl::Choice));
        let controls = choices
            .chain(ChosenPart::ALL.map(FindControl::Part))
            .chain(ExpressionTarget::ALL.map(FindControl::Expressions))
            .chain(buttons.map(FindControl::Button));
        Self { handles: controls.map(|control| (control, app.focus_handle())).collect() }
    }

    /// Returns the focus handle of `control`, if it is one of the window.
    pub(crate) fn of(&self, control: FindControl) -> Option<&FocusHandle> {
        self.handles.iter().find(|(known, _)| *known == control.in_whose_place()).map(|(_, handle)| handle)
    }
}
