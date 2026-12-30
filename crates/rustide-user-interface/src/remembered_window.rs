//! The [`RememberedWindow`] type: the extension point through which what a window shows comes back with a solution.

use std::{any::Any, fmt, path::Path, rc::Rc};

use gpui::App;
use serde_json::Value;

use crate::{Setting, SettingsRegistry};

/// What a window showed, such as what was expanded, selected and at the top in it, as a value of its own that can go to another thread.
pub trait RememberedPlace: Default + Send + 'static {
    /// Returns what is written about this place for the solution at `solution_path`, or `None` when the window shows what it shows at first. This runs in the
    /// background, so it may take a while, and it keeps the value below the limits of the window (SOLSTATE-046).
    ///
    /// Paths are written so that they are found again when the folder of the solution was moved.
    fn to_value(&self, solution_path: &Path) -> Option<Value>;

    /// Returns the place that [`Self::to_value`] wrote as `value`. This runs in the background. The user may have changed the file, so whatever makes no sense
    /// is left out, and the limits hold here too.
    fn from_value(value: &Value, solution_path: &Path) -> Self;
}

/// A window whose place comes back with a solution (specs/shell/solution-folder-state.md, SOLSTATE-040 to SOLSTATE-047). The feature registers it once with
/// [`crate::register_remembered_window`], in its registration function.
///
/// # What a feature gives
///
/// - The name of the window, which is that of its file too, and the setting that decides whether the place comes back, if the user can decide that.
/// - What the window shows now, as a function that is called on the user interface thread each time that it is written. It only takes along what others share
///   already, such as an `Arc`, and leaves the work to [`RememberedPlace::to_value`]. While what was remembered has only come back in part, because a project
///   is still being loaded, it gives the rest too. Otherwise the rest would be forgotten.
/// - What puts a place back. It gets [`RememberedPlace::default`] when nothing is remembered, when the setting is off, and when an agent opened the solution.
///
/// # What a feature may rely on
///
/// - A place is put back once for each solution that is opened, soon after its file was read and before its projects are loaded. What the place names may not
///   be there yet, or never. What the user did in the window meanwhile goes first (SOLSTATE-041).
/// - The place is asked for some seconds after the window's entity has notified its observers, when the solution closes and when Rustide exits. The solution is
///   still there then, but [`crate::SolutionService`] may be in the middle of an update, so the function must not read it.
/// - Reading, writing and working out happen in the background, in the order in which solutions are closed and opened.
/// - In a Rustide without a window nothing of this happens.
pub struct RememberedWindow<Place: RememberedPlace> {
    /// The name of the window, which no other one has: small letters with `-` between the words.
    pub name: &'static str,
    /// The setting that decides whether the place comes back. It is remembered either way.
    pub setting: Option<&'static Setting<bool>>,
    /// Returns what the window shows.
    pub place: Rc<dyn Fn(&App) -> Place>,
    /// Puts back what the window showed.
    pub put_back: PlaceTaker<Place>,
}

/// Puts back what a window showed.
pub type PlaceTaker<Place> = Rc<dyn Fn(Place, &mut App)>;

/// Works out what is written about a place that was taken, for the solution at a path.
pub(crate) type PlaceWriter = Box<dyn FnOnce(&Path) -> Option<Value> + Send>;

/// Returns the place that a value says, for the solution at a path.
pub(crate) type PlaceReader = fn(&Value, &Path) -> ReadPlace;

/// The place of a window whose type only [`RegisteredWindow`] knows.
pub(crate) type ReadPlace = Box<dyn Any + Send>;

/// A [`RememberedWindow`] whatever its place is.
#[derive(Clone)]
pub(crate) struct RegisteredWindow {
    /// The name of the window.
    pub(crate) name: &'static str,
    /// The setting that decides whether the place comes back.
    setting: Option<&'static Setting<bool>>,
    /// Takes what the window shows.
    place: Rc<dyn Fn(&App) -> PlaceWriter>,
    /// Reads what was written.
    pub(crate) reader: PlaceReader,
    /// Puts back what was read, or what a window shows at first.
    put_back: PlaceTaker<Option<ReadPlace>>,
}

impl<Place: RememberedPlace> fmt::Debug for RememberedWindow<Place> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RememberedWindow").field("name", &self.name).field("setting", &self.setting).finish_non_exhaustive()
    }
}

impl RegisteredWindow {
    /// Forgets which type the place of `window` has.
    pub(crate) fn new<Place: RememberedPlace>(window: RememberedWindow<Place>) -> Self {
        let RememberedWindow { name, setting, place, put_back } = window;
        Self {
            name,
            setting,
            place: Rc::new(move |app| {
                let shown = place(app);
                Box::new(move |solution_path| shown.to_value(solution_path))
            }),
            reader: |value, solution_path| Box::new(Place::from_value(value, solution_path)),
            put_back: Rc::new(move |read, app| {
                let remembered = read.and_then(|read| read.downcast::<Place>().ok());
                put_back(remembered.map_or_else(Place::default, |remembered| *remembered), app);
            }),
        }
    }

    /// Takes what the window shows.
    pub(crate) fn place(&self, app: &App) -> PlaceWriter {
        (self.place)(app)
    }

    /// Puts back `read`, unless the user does not want that.
    pub(crate) fn put_back(&self, read: Option<ReadPlace>, app: &mut App) {
        let is_wanted = self.setting.is_none_or(|setting| SettingsRegistry::get(app, setting));
        (self.put_back)(read.filter(|_| is_wanted), app);
    }
}

impl fmt::Debug for RegisteredWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RegisteredWindow").field("name", &self.name).field("setting", &self.setting).finish_non_exhaustive()
    }
}
