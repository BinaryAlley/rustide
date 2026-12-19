//! The [`DocumentChanger`] type.

use std::rc::Rc;

use gpui::{App, Entity, SharedString};
use rustide_editor::{PreparedChange, StepId, TextToChange};
use rustide_text::ReversibleEdits;

use crate::{DocumentView, TextStep};

/// Makes a step of something and returns which one it is, or `None` when the text was that already.
type StepMaker<Change> = Rc<dyn Fn(Change, &mut App) -> Result<Option<StepId>, String>>;

/// Returns whether a document takes a change that was worked out in the background.
type ChangeCheck = Rc<dyn Fn(&PreparedChange, &App) -> bool>;

/// Reads the text of a document for working out a change in the background.
type TextReader = Rc<dyn Fn(&App) -> Option<TextToChange>>;

/// Takes back a change that was made before the document was opened.
type ChangeReverser = Rc<dyn Fn(&ReversibleEdits, SharedString, &mut App) -> Result<StepId, String>>;

/// The ways in which the text of a document changes as one step, whatever kind of editor shows it. [`crate::DocumentEntry`] says who may use them.
#[derive(Clone)]
pub(crate) struct DocumentChanger {
    /// Changes the text in few places.
    pub(crate) change_text: StepMaker<TextStep>,
    /// Reads the text for working out a change in the background.
    pub(crate) text_to_change: TextReader,
    /// Tells whether such a change still fits.
    pub(crate) takes_change: ChangeCheck,
    /// Puts such a change in place, as a step with this name.
    pub(crate) put_change: StepMaker<(PreparedChange, SharedString)>,
    /// Takes back a change that was made before the document was opened.
    pub(crate) take_back_change: ChangeReverser,
}

impl DocumentChanger {
    /// Creates what changes the text of the document shown by `view`.
    pub(crate) fn new<V: DocumentView>(view: &Entity<V>) -> Self {
        let [changed, read, checked, placed, reversed] = [(); 5].map(|()| view.clone());
        Self {
            change_text: Rc::new(move |step, app| changed.update(app, |document, context| document.change_text(step, context))),
            text_to_change: Rc::new(move |app| read.read(app).text_to_change()),
            takes_change: Rc::new(move |change, app| checked.read(app).takes_change(change)),
            put_change: Rc::new(move |(change, name), app| placed.update(app, |document, context| document.put_change(change, name, context))),
            take_back_change: Rc::new(move |change, name, app| reversed.update(app, |document, context| document.take_back_change(change, name, context))),
        }
    }
}
