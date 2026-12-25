//! The [`PointedValues`] type.

use std::{fmt, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{AnyView, App, Global, Pixels, Size, Task, Window};
use rustide_editor::StructureProvider;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::RegistrationError;

/// Says whether values can be there now.
pub type PointedValuePresence = Rc<dyn Fn(&App) -> bool>;

/// Finds the value that a place in a text stands for.
pub type PointedValueFinder = Rc<dyn Fn(PointedText, &mut App) -> Task<Option<PointedValue>>>;

/// Returns how large the view of a value wants to be when it has at most the given room.
pub type PointedValueSize = Rc<dyn Fn(Size<Pixels>, &mut Window, &mut App) -> Size<Pixels>>;

/// Who asks for a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueRequester {
    /// The pointer, which rests there. Only a value that there is gets a box, or one that takes a moment to come.
    Pointer,
    /// A command that the user or an agent ran for the caret. It gets a box in any case, which says why when there is no value.
    Command,
}

/// The place in a text whose value is asked for.
#[derive(Clone)]
pub struct PointedText {
    /// The file.
    pub path: PathBuf,
    /// Its text as the editor shows it.
    pub snapshot: TextSnapshot,
    /// The place in it: of the pointer the beginning of the character that it is on, of a command the caret or the beginning of the name at it.
    pub position: ByteOffset,
    /// What knows the structure of the text.
    pub provider: Arc<dyn StructureProvider>,
    /// Who asks.
    pub requester: ValueRequester,
}

/// A value with the view that shows it.
pub struct PointedValue {
    /// What the text says that has the value. The pointer can move in it while the box stays.
    pub range: Range<ByteOffset>,
    /// The view. It has no border, which the box draws.
    pub view: AnyView,
    /// Says how large the view is to be. It is called whenever the box is drawn.
    pub size: PointedValueSize,
    /// Says whether the box stays when the pointer goes elsewhere. It closes in all other ways as before.
    pub stays_open: PointedValuePresence,
    /// Ends when the value is not there any more, and says why.
    pub until: Task<ValueEnding>,
}

/// Why a value is not there any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueEnding {
    /// It is out of date. The box closes.
    OutOfDate,
    /// The feature had opened the box before it knew the value, and there is none. The box makes room for what the name means.
    NoValue,
}

/// The registered feature.
struct RegisteredValues(Rc<PointedValues>);

impl Global for RegisteredValues {}

/// The extension point for a box with the value of the name under the pointer, over the text of an editor. The debugger's values use it (VARIABLES-041).
///
/// # What a feature provides
///
/// One finder of values, with [`register_pointed_values`].
///
/// # What it gets
///
/// The place with the text as the editor shows it at that moment, and who asks ([`PointedText`]).
///
/// # What it may rely on
///
/// - While [`Self::is_there`] says that there are values, the editor asks once each time the pointer has rested on a name (SYMINFO-001), and for its command.
///   Only when the answer is `None` does it go on to what the name means, so that there is never more than one box.
/// - Dropping the task that [`Self::find`] returned is how the editor says that nobody waits for the value any more.
/// - The editor puts the view into the box in which it also shows what a name means, at the same place, and closes it for the same reasons, but not for a click
///   in it. Letting go of the view is how it says that the box is closed, so a feature that wants to know it observes the release of the view.
/// - When the text or what is on the screen of it has changed before the answer came, the answer is dropped.
///
/// # What it must do
///
/// - Return at once from every function (AGENTS.md rule 24). [`Self::is_there`] is called for every movement of the pointer.
/// - Begin nothing new for a request whose task was dropped, because the pointer has gone on.
/// - Open the box for [`ValueRequester::Pointer`] before the value is known only when that takes a moment, and end [`PointedValue::until`] with
///   [`ValueEnding::NoValue`] when there turns out to be none, so that the editor goes on to what the name means.
/// - End [`PointedValue::until`] with [`ValueEnding::OutOfDate`] as soon as the value is out of date.
pub struct PointedValues {
    /// Says whether values can be there now.
    pub is_there: PointedValuePresence,
    /// Finds a value.
    pub find: PointedValueFinder,
}

impl fmt::Debug for PointedText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PointedText")
            .field("path", &self.path)
            .field("position", &self.position)
            .field("requester", &self.requester)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for PointedValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PointedValue").field("range", &self.range).finish_non_exhaustive()
    }
}

impl fmt::Debug for PointedValues {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PointedValues").finish_non_exhaustive()
    }
}

impl PointedValues {
    /// Returns what is registered in `app`, if anything is.
    pub fn of(app: &App) -> Option<Rc<Self>> {
        app.try_global::<RegisteredValues>().map(|registered| Rc::clone(&registered.0))
    }

    /// Returns whether a feature is registered in `app` that can have values now.
    pub fn are_there(app: &App) -> bool {
        Self::of(app).is_some_and(|values| (values.is_there)(app))
    }
}

/// Makes `values` the ones that every text editor of `app` shows at the pointer. [`PointedValues`] says what that means for the feature.
///
/// # Errors
///
/// Returns [`RegistrationError::PointedValuesTaken`] when a feature has registered some, because there is one box.
pub fn register_pointed_values(app: &mut App, values: PointedValues) -> Result<(), RegistrationError> {
    if app.has_global::<RegisteredValues>() {
        return Err(RegistrationError::PointedValuesTaken);
    }
    app.set_global(RegisteredValues(Rc::new(values)));
    Ok(())
}
