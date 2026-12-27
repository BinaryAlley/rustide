//! The [`ComparedFileList`] trait: the files among which a comparison belongs to one (COMPARE-041).

use std::rc::Rc;

use gpui::{App, Context, Task};
use rustide_editor::{EditorModel, Selection};
use rustide_text::ComparedSide;
use rustide_user_interface::StatusMessage;

use crate::ComparisonDocument;

/// What the status bar says when there is no difference in the direction, and no other file (COMPARE-040, COMPARE-041).
const NO_MORE_DIFFERENCES: &str = "There are no more differences.";

/// What is still to be found out about a step to another file: it ends with why there was none after all.
pub type StepUnderWay = Task<Result<(), String>>;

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
/// They call it once, and again only when what it returned has ended with an error; the comparison that is shown then is another one, which the feature creates
/// with the direction that it was given.
pub trait ComparedFileList {
    /// Returns whether there is a file in `direction` from the one that is compared. For an agent it is one whose name is open to it, as long as nobody has
    /// looked for that agent where its path leads; [`Self::open_file`] looks before it opens anything.
    fn has_file(&self, direction: StepDirection, app: &App) -> bool;

    /// Shows the comparison of the file in `direction` from the one that is compared, as soon as it is read. When it has to be looked up first which file that
    /// is, as for an agent, it returns what ends once that is known: an agent is told that its command has ended only then (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not, such as that there is none.
    fn open_file(&self, direction: StepDirection, app: &mut App) -> Result<Option<StepUnderWay>, String>;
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

    /// Goes on to the file in `direction` when this is the second press, and otherwise says how to go on, or that there is nothing more. Returns what is still
    /// under way, if something is.
    ///
    /// # Errors
    ///
    /// Returns that the other file is being read already, or why it cannot be opened.
    pub(crate) fn step_to_file(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<Option<StepUnderWay>, String> {
        let caret = self.caret_place(context);
        let Some(place) = self.in_list.as_mut().filter(|place| place.list.has_file(direction, context)) else {
            StatusMessage::set(context, NO_MORE_DIFFERENCES);
            return Ok(None);
        };
        if place.is_left {
            return Err("The next file is being read.".to_owned());
        }
        if place.first_press.replace((direction, caret)) != Some((direction, caret)) {
            StatusMessage::set(context, how_to_go_on(direction));
            return Ok(None);
        }
        let list = Rc::clone(&place.list);
        let under_way = list.open_file(direction, context)?;
        take_hint_back(direction, context);
        self.set_left(true);
        Ok(under_way.map(|step| {
            context.spawn(async move |view, task_context| {
                let ended = step.await;
                if ended.is_err() {
                    // This comparison stays, so it can be left another time.
                    let stayed = view.update(task_context, |this, _| this.set_left(false));
                    tracing::trace!(is_open = stayed.is_ok(), "there was no other file to go on to");
                }
                ended
            })
        }))
    }

    /// Notes whether another file was opened, so that this comparison only stays until that is read.
    fn set_left(&mut self, is_left: bool) {
        if let Some(place) = &mut self.in_list {
            place.is_left = is_left;
            // Whoever presses next in a comparison that stays begins anew.
            place.first_press = None;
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
