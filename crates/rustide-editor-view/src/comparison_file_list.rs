//! The [`ComparedFileList`] trait: the files among which a comparison belongs to one (COMPARE-041).

use std::rc::Rc;

use gpui::{App, Context};
use rustide_editor::{EditorModel, Selection};
use rustide_text::ComparedSide;
use rustide_user_interface::StatusMessage;

use crate::ComparisonDocument;

/// What the status bar says when there is no difference in the direction, and no other file (COMPARE-040, COMPARE-041).
const NO_MORE_DIFFERENCES: &str = "There are no more differences.";
/// Which way a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepDirection {
    /// To the next difference, that starts below the caret's row, or the next file.
    Next,
    /// To the nearest difference that starts above it, or the previous file.
    Previous,
}

/// The list of files that a comparison belongs to, so that F8 and Shift+F8 go on from file to file (COMPARE-041).
///
/// # The contract
///
/// A feature that shows a list of files beside a comparison provides this with [`crate::ComparisonOfVersions::create_in_list`]. It is asked on the user
/// interface thread, while the comparison is in use, so it must neither read or change that comparison nor wait for anything. Both functions act on behalf of
/// whoever runs the command, so for an agent they pass over the files that are closed to it.
///
/// It gets in return: the commands of comparisons say how to go on after the last difference, and call [`Self::open_file`] when the same command is run again.
/// They call it once; the comparison that is shown then is another one, which the feature creates with the direction that it was given. When no other one opens
/// after all, the feature calls [`ComparisonDocument::stay_in_list`], so that whoever is next can go on from there.
pub trait ComparedFileList {
    /// Returns whether there is a file in `direction` from the one that is compared. For an agent it is one whose name is open to it, as long as nobody has
    /// looked for that agent where its path leads; [`Self::open_file`] looks before it opens anything.
    fn has_file(&self, direction: StepDirection, app: &App) -> bool;

    /// Shows the comparison of the file in `direction` from the one that is compared, as soon as it is read.
    ///
    /// # Errors
    ///
    /// Returns why not, such as that there is none.
    fn open_file(&self, direction: StepDirection, app: &mut App) -> Result<(), String>;
}

/// The place of a comparison in a list of files.
pub(crate) struct PlaceInFileList {
    /// The list.
    list: Rc<dyn ComparedFileList>,
    /// The first of two presses that go on to another file: its direction, and where the caret was.
    first_press: Option<(StepDirection, CaretPlace)>,
    /// Whether another file was opened, so that this comparison only stays until that is read.
    is_left: bool,
}

/// The side with the keyboard, and its selection once it has a text.
type CaretPlace = (ComparedSide, Option<Selection>);

impl PlaceInFileList {
    /// Returns the place in `list` of the file that is compared.
    pub(crate) fn new(list: Rc<dyn ComparedFileList>) -> Self {
        Self { list, first_press: None, is_left: false }
    }
}

impl ComparisonDocument {
    /// Returns whether another file can be gone to in `direction`.
    pub(crate) fn has_file(&self, direction: StepDirection, app: &App) -> bool {
        self.in_list.as_ref().is_some_and(|place| place.list.has_file(direction, app))
    }

    /// Goes on to the file in `direction` when this is the second press, and otherwise says how to go on, or that there is nothing more.
    ///
    /// # Errors
    ///
    /// Returns that the other file is being read already, or why it cannot be opened.
    pub(crate) fn step_to_file(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let caret = self.caret_place(context);
        let Some(place) = self.in_list.as_mut().filter(|place| place.list.has_file(direction, context)) else {
            StatusMessage::set(context, NO_MORE_DIFFERENCES);
            return Ok(());
        };
        if place.is_left {
            return Err("The next file is being read.".to_owned());
        }
        if place.first_press.replace((direction, caret)) != Some((direction, caret)) {
            StatusMessage::set(context, how_to_go_on(direction));
            return Ok(());
        }
        let list = Rc::clone(&place.list);
        list.open_file(direction, context)?;
        take_hint_back(direction, context);
        if let Some(left) = &mut self.in_list {
            left.is_left = true;
            left.first_press = None;
        }
        Ok(())
    }

    /// Notes that no other file is opened in place of this one, although [`ComparedFileList::open_file`] had begun to.
    pub fn stay_in_list(&mut self) {
        if let Some(place) = &mut self.in_list {
            place.is_left = false;
        }
    }

    /// Makes the next press a first one again, because something else was done, and takes away what the status bar says of the second one.
    pub(crate) fn forget_first_press(&mut self, app: &mut App) {
        if let Some((direction, _)) = self.in_list.as_mut().and_then(|place| place.first_press.take()) {
            take_hint_back(direction, app);
        }
    }

    /// Makes the next press a first one again when the caret has moved since the first.
    pub(crate) fn follow_caret_after_press(&mut self, app: &mut App) {
        let caret = self.caret_place(app);
        if self.in_list.as_ref().and_then(|place| place.first_press).is_some_and(|(_, known)| known != caret) {
            self.forget_first_press(app);
        }
    }

    /// Returns where the caret is.
    fn caret_place(&self, app: &App) -> CaretPlace {
        let side = self.keyboard_side();
        (side, self.editor(side).read(app).model().map(EditorModel::selection))
    }
}

/// Returns what the status bar says after the first press in `direction`.
const fn how_to_go_on(direction: StepDirection) -> &'static str {
    match direction {
        StepDirection::Next => "Press F8 again for the next file.",
        StepDirection::Previous => "Press Shift+F8 again for the previous file.",
    }
}

/// Takes back what the status bar says after the first press in `direction`, unless it says something else by now.
fn take_hint_back(direction: StepDirection, app: &mut App) {
    if StatusMessage::text(app) == how_to_go_on(direction) {
        StatusMessage::set(app, StatusMessage::READY);
    }
}
