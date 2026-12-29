//! Going from method to method (DOCWELL-056): the commands Next Method and Previous Method.

use std::rc::Rc;

use gpui::{App, Context};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_language::CompletionItemKind;
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, TextSurfaceFocus};

use crate::{
    EditorView, completion_commands::PATH_PARAMETERS, editor_commands::target_editor, editor_navigation::NavigationReport, editor_view::PlaceToShow,
    go_to_line::register_for_editor,
};

/// Edit > Next Method.
const NEXT_METHOD: CommandId = CommandId::new("edit.next-method");

/// Edit > Previous Method.
const PREVIOUS_METHOD: CommandId = CommandId::new("edit.previous-method");

/// Which method a command goes to, seen from the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MethodDirection {
    /// The first one that begins behind it.
    Next,
    /// The last one that begins before it.
    Previous,
}

impl MethodDirection {
    /// Returns the one of `names`, the places where the names of the methods begin, that lies this way from `caret`.
    fn choose(self, names: impl Iterator<Item = ByteOffset>, caret: ByteOffset) -> Option<ByteOffset> {
        match self {
            Self::Next => names.filter(|name| *name > caret).min(),
            Self::Previous => names.filter(|name| *name < caret).max(),
        }
    }

    /// Returns what is said when no method lies this way.
    const fn nothing_there(self) -> &'static str {
        match self {
            Self::Next => "No method begins behind the caret.",
            Self::Previous => "No method begins before the caret.",
        }
    }
}

impl EditorView {
    /// Puts the caret before the name of the method that lies in `direction`, with the types and members that are known already.
    ///
    /// # Errors
    ///
    /// Returns that the methods are not known, or that there is none that way. The caret then stays.
    fn go_to_method(&mut self, direction: MethodDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let model = self.model_mut()?;
        let outline = model.navigation_outline().ok_or_else(|| "The methods of this file are not known.".to_owned())?;
        let methods = outline.types().iter().flat_map(|navigation_type| &navigation_type.members).filter(|member| is_method(member.kind));
        let name = direction.choose(methods.map(|member| member.name_range.start), model.selection().head);
        let name = name.ok_or_else(|| direction.nothing_there().to_owned())?;
        let position = model.snapshot().position_of(name);
        self.go_to_place(position..position, PlaceToShow::Caret, NavigationReport::MovementsAndEdits, context);
        self.wanted_focus = Some(TextSurfaceFocus::Text);
        Ok(())
    }
}

/// Returns whether members of the kind `kind` are methods. Constructors and operators are listed as such.
fn is_method(kind: CompletionItemKind) -> bool {
    matches!(kind, CompletionItemKind::Method | CompletionItemKind::ExtensionMethod)
}

/// Registers the commands. They are disabled while the methods of the text are not known.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_method_navigation(app: &mut App) -> Result<(), CommandError> {
    let knows_methods = |enabled_app: &App| {
        target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some_and(|model| model.navigation_outline().is_some()))
    };
    for id in [NEXT_METHOD, PREVIOUS_METHOD] {
        CommandDispatcher::set_enablement(app, id, Rc::new(knows_methods));
    }
    let next = Command::new(NEXT_METHOD, "Next Method").with_parameters(PATH_PARAMETERS);
    register_for_editor(app, next, |view, _, context| view.go_to_method(MethodDirection::Next, context))?;
    let previous = Command::new(PREVIOUS_METHOD, "Previous Method").with_parameters(PATH_PARAMETERS);
    register_for_editor(app, previous, |view, _, context| view.go_to_method(MethodDirection::Previous, context))
}
