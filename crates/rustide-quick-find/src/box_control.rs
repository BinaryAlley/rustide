//! The [`BoxControl`] type.

use gpui::SharedString;
use rustide_text_search::SearchOption;
use serde_json::{Map, Value};

use crate::{box_choice::BoxChoice, box_look::BoxLook, search_step::StepDirection};

/// A control of the box that has a tooltip (QUICKFIND-057). The small arrow at Find Next and the grip have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxControl {
    /// The button that switches between the two forms.
    ReplaceSwitch,
    /// The search text.
    Text,
    /// The arrow of its list.
    TextList,
    /// The cross in it.
    ClearText,
    /// The button that goes to the next match, or to the previous one after Find Previous.
    FindNext,
    /// The button that closes the box.
    Close,
    /// The new text.
    NewText,
    /// The arrow of its list.
    NewTextList,
    /// The button that replaces the selected match.
    ReplaceNext,
    /// The button that replaces all matches.
    ReplaceAll,
    /// The button of an option.
    Option(SearchOption),
    /// The button that switches Preserve case.
    PreserveCase,
    /// The button "(a)+", which opens the list of expressions.
    Expressions,
    /// Where to search.
    Place,
}

impl BoxControl {
    /// Every control.
    const ALL: [Self; 16] = [
        Self::ReplaceSwitch,
        Self::Text,
        Self::TextList,
        Self::ClearText,
        Self::FindNext,
        Self::Close,
        Self::NewText,
        Self::NewTextList,
        Self::ReplaceNext,
        Self::ReplaceAll,
        Self::Option(SearchOption::MatchCase),
        Self::Option(SearchOption::MatchWholeWord),
        Self::Option(SearchOption::UseRegularExpressions),
        Self::PreserveCase,
        Self::Expressions,
        Self::Place,
    ];

    /// Returns the tooltips of the controls that a box with `look` shows, by the names of the controls. It `has_new_text` in the form with Replace.
    pub(crate) fn tooltips_state(look: &BoxLook, has_new_text: bool) -> Value {
        let shown = Self::ALL.into_iter().filter(|control| control.is_shown(look, has_new_text));
        Value::Object(shown.map(|control| (control.name().to_owned(), control.tooltip(look).as_ref().into())).collect::<Map<_, _>>())
    }

    /// Returns the tooltip that the control has in a box with `look`.
    pub(crate) fn tooltip(self, look: &BoxLook) -> SharedString {
        let text = match self {
            Self::ReplaceSwitch => "Switch between finding and replacing",
            Self::Text => return look.error.clone().map_or_else(|| "Search term".into(), SharedString::from),
            Self::TextList | Self::NewTextList => "Show Dropdown",
            Self::ClearText if look.is_searching => "Stop search",
            Self::ClearText => "Clear search",
            Self::FindNext => match look.direction {
                StepDirection::Next => "Find Next (F3)",
                StepDirection::Previous => "Find Previous (Shift+F3)",
            },
            Self::Close => "Close",
            Self::NewText => "Replacement term",
            Self::ReplaceNext => "Replace next (Alt+R)",
            Self::ReplaceAll => "Replace all (Alt+A)",
            Self::Option(SearchOption::MatchCase) => "Match case (Alt+C)",
            Self::Option(SearchOption::MatchWholeWord) => "Match whole word (Alt+W)",
            Self::Option(SearchOption::UseRegularExpressions) => "Use Regular Expressions (Alt+E)",
            Self::PreserveCase => "Preserve case (Alt+V)",
            Self::Expressions => "Insert an expression",
            Self::Place => return look.place_label.clone(),
        };
        text.into()
    }

    /// Returns what the state calls the control.
    const fn name(self) -> &'static str {
        match self {
            Self::ReplaceSwitch => "replaceSwitch",
            Self::Text => BoxChoice::TEXT,
            Self::TextList => "textList",
            Self::ClearText => "clearText",
            Self::FindNext => "findNext",
            Self::Close => "close",
            Self::NewText => BoxChoice::NEW_TEXT,
            Self::NewTextList => "newTextList",
            Self::ReplaceNext => "replaceNext",
            Self::ReplaceAll => "replaceAll",
            Self::Option(option) => option.name(),
            Self::PreserveCase => BoxChoice::PRESERVE_CASE,
            Self::Expressions => "expressions",
            Self::Place => BoxChoice::PLACE,
        }
    }

    /// Returns whether a box with `look` shows the control.
    const fn is_shown(self, look: &BoxLook, has_new_text: bool) -> bool {
        match self {
            Self::ClearText => !look.query.unguarded().text.is_empty(),
            Self::NewText | Self::NewTextList | Self::ReplaceNext | Self::ReplaceAll | Self::PreserveCase => has_new_text,
            Self::Expressions => look.query.unguarded().should_use_expressions,
            Self::ReplaceSwitch | Self::Text | Self::TextList | Self::FindNext | Self::Close | Self::Option(_) | Self::Place => true,
        }
    }
}
