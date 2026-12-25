//! The [`BoxControl`], [`BoxList`] and [`BoxFocus`] types: the controls of the box Breakpoint Settings and which of them has the focus (BREAKPOINT-096).

use gpui::{App, FocusHandle, Window};

use crate::condition_row::ConditionKind;

/// What the names begin with by which tests find the parts of the box.
pub(crate) const BOX_NAME: &str = "breakpoint-box";

/// A control of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BoxControl {
    /// The link with the place of the breakpoint.
    Location,
    /// The check box Conditions.
    Conditions,
    /// A list.
    List(BoxList),
    /// The text box of the condition that is edited.
    ConditionText,
    /// Cancel behind that text box.
    ConditionCancel,
    /// The text of a condition that is taken over.
    ConditionLink(ConditionKind),
    /// The cross behind that text.
    ConditionCross(ConditionKind),
    /// Add condition.
    AddCondition,
    /// The check box Actions.
    Actions,
    /// The text box of the message while it is edited.
    MessageText,
    /// Cancel behind that text box.
    MessageCancel,
    /// The message that is taken over.
    MessageLink,
    /// The cross behind that message.
    MessageCross,
    /// The check box Continue code execution.
    Continue,
    /// The check box Disable breakpoint once hit.
    OnceHit,
    /// The check box Only enable when the following breakpoint is hit.
    Waits,
    /// The button Close.
    Close,
}

/// A control of the box that opens a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BoxList {
    /// That with the kinds of the condition of this kind.
    Kind(ConditionKind),
    /// That with the comparisons of the condition of this kind.
    Comparison(ConditionKind),
    /// That with the breakpoints that this one can wait for.
    Awaited,
}

impl BoxControl {
    /// Every control.
    const ALL: [Self; 23] = [
        Self::Location,
        Self::Conditions,
        Self::List(BoxList::Kind(ConditionKind::Expression)),
        Self::List(BoxList::Kind(ConditionKind::HitCount)),
        Self::List(BoxList::Comparison(ConditionKind::Expression)),
        Self::List(BoxList::Comparison(ConditionKind::HitCount)),
        Self::ConditionText,
        Self::ConditionCancel,
        Self::ConditionLink(ConditionKind::Expression),
        Self::ConditionLink(ConditionKind::HitCount),
        Self::ConditionCross(ConditionKind::Expression),
        Self::ConditionCross(ConditionKind::HitCount),
        Self::AddCondition,
        Self::Actions,
        Self::MessageText,
        Self::MessageCancel,
        Self::MessageLink,
        Self::MessageCross,
        Self::Continue,
        Self::OnceHit,
        Self::Waits,
        Self::List(BoxList::Awaited),
        Self::Close,
    ];

    /// Returns what tests find it by.
    pub(crate) fn selector(self) -> String {
        let name = match self {
            Self::Location => "location",
            Self::Conditions => "conditions",
            Self::List(BoxList::Kind(kind)) => return format!("{BOX_NAME}-kind-{}", kind.name()),
            Self::List(BoxList::Comparison(kind)) => return format!("{BOX_NAME}-comparison-{}", kind.name()),
            Self::ConditionText => "condition-text",
            Self::ConditionCancel => "condition-cancel",
            Self::ConditionLink(kind) => return format!("{BOX_NAME}-condition-{}", kind.name()),
            Self::ConditionCross(kind) => return format!("{BOX_NAME}-remove-{}", kind.name()),
            Self::AddCondition => "add-condition",
            Self::Actions => "actions",
            Self::MessageText => "message-text",
            Self::MessageCancel => "message-cancel",
            Self::MessageLink => "message",
            Self::MessageCross => "remove-message",
            Self::Continue => "continue",
            Self::OnceHit => "once-hit",
            Self::Waits => "waits",
            Self::List(BoxList::Awaited) => "awaited",
            Self::Close => "close",
        };
        format!("{BOX_NAME}-{name}")
    }

    /// Returns whether it is a text box, which has keys of its own.
    pub(crate) const fn is_text_box(self) -> bool {
        matches!(self, Self::ConditionText | Self::MessageText)
    }
}

/// The focus of each control, and that of the box around them.
#[derive(Debug, Clone)]
pub(crate) struct BoxFocus {
    /// That of the box itself, which has it when none of its controls does.
    pub(crate) root: FocusHandle,
    /// That of the row around the text box of the condition that is edited: what is in it belongs to the text.
    pub(crate) condition_row: FocusHandle,
    /// That of the row around the text box of the message.
    pub(crate) message_row: FocusHandle,
    /// That of every control.
    handles: Vec<(BoxControl, FocusHandle)>,
}

impl BoxFocus {
    /// Creates the focus handles. The text boxes bring their own: `condition_text` and `message_text`.
    pub(crate) fn new(condition_text: &FocusHandle, message_text: &FocusHandle, app: &App) -> Self {
        let brought = [(BoxControl::ConditionText, condition_text), (BoxControl::MessageText, message_text)];
        let handle =
            |control| brought.iter().find(|(known, _)| *known == control).map_or_else(|| app.focus_handle(), |(_, focus_handle)| (*focus_handle).clone());
        Self {
            root: app.focus_handle(),
            condition_row: app.focus_handle(),
            message_row: app.focus_handle(),
            handles: BoxControl::ALL.map(|control| (control, handle(control))).to_vec(),
        }
    }

    /// Returns the focus handle of `control`.
    pub(crate) fn of(&self, control: BoxControl) -> &FocusHandle {
        self.handles.iter().find(|(known, _)| *known == control).map_or(&self.root, |(_, handle)| handle)
    }

    /// Returns the control that has the focus in `window`.
    pub(crate) fn focused(&self, window: &Window) -> Option<BoxControl> {
        self.handles.iter().find(|(_, handle)| handle.is_focused(window)).map(|(control, _)| *control)
    }

    /// Returns whether the box or something in it has the focus in `window`, also a control that is not drawn any more.
    pub(crate) fn is_inside(&self, window: &Window) -> bool {
        self.focused(window).is_some() || [&self.root, &self.condition_row, &self.message_row].into_iter().any(|handle| handle.is_focused(window))
    }
}
