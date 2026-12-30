//! The [`HintParts`] type.

use std::{
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{AnyView, App, FocusHandle, Global, KeyDownEvent, Pixels, Window};
use rustide_commands::CommandId;
use rustide_language::CallingMethod;
use rustide_text::LineIndex;

use crate::RegistrationError;

/// Closes the box of a part of a reference hint, for the feature with the box as for a person (REFHINT-071).
pub const CLOSE_HINT_BOX: CommandId = CommandId::new("editor.close-hint-box");

/// Returns the files of the projects whose methods the parts are about.
pub type CallerProjects = Rc<dyn Fn(&App) -> Arc<[PathBuf]>>;

/// Returns the parts that the line above a member has.
pub type HintPartFinder = Rc<dyn Fn(&HintedDeclaration, &App) -> Vec<HintPart>>;

/// Creates the view of the box that is open, whose keyboard is the given one, or returns `None` when there is nothing to show any more.
pub type HintBoxMaker = Rc<dyn Fn(&FocusHandle, &mut Window, &mut App) -> Option<HintBox>>;

/// Returns how high the view of a box wants to be.
pub type HintBoxHeight = Rc<dyn Fn(&App) -> Pixels>;

/// Handles a key in a box, and returns whether it was one of its keys.
pub type HintBoxKeys = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App) -> bool>;

/// A member of a type with a reference hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintedDeclaration {
    /// The file.
    pub path: Arc<Path>,
    /// The line where the member begins, above which the hint stands.
    pub line: LineIndex,
    /// The full name of the type that it is in, as the navigation bar shows it.
    pub type_name: String,
    /// Its name.
    pub member_name: String,
    /// The methods of [`HintParts::caller_projects`] that use it in their own body, as far as they are known.
    pub callers: Arc<[CallingMethod]>,
}

/// On which side of the number of references a part stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HintPartPlace {
    /// Left of it.
    Before,
    /// Right of it.
    After,
}

impl HintPartPlace {
    /// Returns the name of the place for automation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// A part of the line above a member (REFHINT-070).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintPart {
    /// What tells it apart from the other parts of the line.
    pub id: &'static str,
    /// Where it stands.
    pub place: HintPartPlace,
    /// The name of its glyph.
    pub icon: &'static str,
    /// The text behind the glyph, if it has one.
    pub text: Option<String>,
    /// What the glyph means, with the key.
    pub tooltip: String,
    /// The command that a click runs, with the `path` of the file and the `line` counted from 1.
    pub command: CommandId,
}

/// What the box of a part shows (REFHINT-071).
pub struct HintBox {
    /// The view. It has no border, which the box draws.
    pub view: AnyView,
    /// Says how high it is to be. It is called whenever the box is drawn.
    pub height: HintBoxHeight,
    /// Has the keys while the box has the keyboard, except Esc, which closes it.
    pub key_down: HintBoxKeys,
}

/// The registered feature.
struct RegisteredHintParts(Rc<HintParts>);

impl Global for RegisteredHintParts {}

/// How often the parts have changed. Editors observe it.
#[derive(Debug, Default)]
pub struct HintPartChanges(u64);

impl Global for HintPartChanges {}

/// The extension point for more parts in the line of the reference hints. The Test Explorer puts the state of tests there (TESTEXP-080 to TESTEXP-082).
///
/// # What a feature provides
///
/// One set of functions, with [`register_hint_parts`].
///
/// # What it gets
///
/// The member with its names and with the methods that use it ([`HintedDeclaration`]). The editor asks the language service for these, in view and in the
/// background (REFHINT-034), but only in the projects that [`Self::caller_projects`] names, and not at all while it names none.
///
/// # What it may rely on
///
/// - The parts are asked for at each drawing and for the state that agents read, for hints in view only, and drawn as they are.
/// - To open a box, the command of a part finds the member with [`crate::TextSurfaceHandle::hinted_declaration`], keeps what the box is about, and calls
///   [`crate::TextSurfaceHandle::open_hint_box`]. The editor calls [`Self::box_view`] when it draws the box, which without a drawn window is never.
/// - [`Self::box_closed`] is called once whenever that box closes, whatever closed it, but not when another call opens a box in its place.
///
/// # What it must do
///
/// - Return at once from every function (AGENTS.md rule 24): [`Self::parts_of`] looks up what is known and works nothing out.
/// - Call [`hint_parts_changed`] when the parts or the projects have changed.
/// - Leave out what an agent may not read, which [`crate::FileAccess::now`] says.
/// - Close its box with [`CLOSE_HINT_BOX`].
pub struct HintParts {
    /// The projects whose methods are of interest.
    pub caller_projects: CallerProjects,
    /// The parts of a member.
    pub parts_of: HintPartFinder,
    /// The view of the open box.
    pub box_view: HintBoxMaker,
    /// Told that the box has closed.
    pub box_closed: Rc<dyn Fn(&mut App)>,
}

impl fmt::Debug for HintBox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HintBox").finish_non_exhaustive()
    }
}

impl fmt::Debug for HintParts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HintParts").finish_non_exhaustive()
    }
}

impl HintParts {
    /// Returns what is registered in `app`, if anything is.
    pub fn of(app: &App) -> Option<Rc<Self>> {
        app.try_global::<RegisteredHintParts>().map(|registered| Rc::clone(&registered.0))
    }
}

/// Makes `parts` the ones that every text editor of `app` shows. [`HintParts`] says what that means for the feature.
///
/// # Errors
///
/// Returns [`RegistrationError::HintPartsTaken`] when a feature has registered some, because there is one box.
pub fn register_hint_parts(app: &mut App, parts: HintParts) -> Result<(), RegistrationError> {
    if app.has_global::<RegisteredHintParts>() {
        return Err(RegistrationError::HintPartsTaken);
    }
    app.set_global(RegisteredHintParts(Rc::new(parts)));
    hint_parts_changed(app);
    Ok(())
}

/// Lets the editors of `app` draw the parts again, and ask for the callers when the projects are others.
pub fn hint_parts_changed(app: &mut App) {
    let changes = app.default_global::<HintPartChanges>();
    changes.0 = changes.0.wrapping_add(1);
}
