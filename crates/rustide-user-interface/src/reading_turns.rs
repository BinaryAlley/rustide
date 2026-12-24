//! The [`ReadingTurns`] type: in which order the documents that come back with a solution are read.

use std::{
    collections::VecDeque,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use futures_channel::oneshot;
use gpui::{App, Global};
use parking_lot::Mutex;

/// How many documents of the line are read at the same time, once the first one was read.
const READ_AT_ONCE: usize = 4;

/// In which order documents are read when many are opened at once, as when they come back with a solution (SOLSTATE-022).
///
/// An editor that reads a file in the background calls [`Self::take`] while it is being opened, and waits for [`PendingTurn::begin`] in the background right
/// before it reads. It keeps the [`ReadingTurn`] that it gets until it shows the file. A document that is opened by itself has its turn at once. Those that
/// are opened together stand in line, before those that still wait from earlier: the first is read alone, then a few at a time, and one that becomes the active
/// document is next.
#[derive(Debug, Clone, Default)]
pub struct ReadingTurns {
    /// The line, shared with the turns that were given.
    line: Arc<Mutex<ReadingLine>>,
}

impl Global for ReadingTurns {}

/// Who waits for a turn and how many have one.
#[derive(Debug, Default)]
struct ReadingLine {
    /// Whether a document that is opened now goes into the line.
    is_lining_up: bool,
    /// The files that wait, the next one first, with where their turn goes.
    waiting: VecDeque<(PathBuf, oneshot::Sender<ReadingTurn>)>,
    /// How many documents of the line are being read.
    reading: usize,
    /// How many turns were given so far, which numbers them.
    given: u64,
    /// The number of the turn that the others wait for, because its document is the one that came on screen last.
    awaited: Option<u64>,
}

impl ReadingLine {
    /// Counts one more document that is being read, on screen or not, and returns the number of its turn.
    fn count(&mut self, is_on_screen: bool) -> u64 {
        self.reading += 1;
        self.given += 1;
        if is_on_screen {
            self.awaited = Some(self.given);
        }
        self.given
    }
}

/// The turn that an editor waits for before it reads its file.
#[derive(Debug)]
pub struct PendingTurn {
    /// Where the turn comes, or `None` when there is nothing to wait for.
    turn: Option<oneshot::Receiver<ReadingTurn>>,
}

/// The turn to read a file. The next document has its turn when this is dropped.
#[derive(Debug)]
pub struct ReadingTurn {
    /// The line that the document stood in, if it did.
    line: Option<ReadingTurns>,
    /// Which turn of the line it is.
    number: u64,
}

impl ReadingTurns {
    /// Returns the turn of the document at `path`, which is being opened.
    pub fn take(app: &mut App, path: &Path) -> PendingTurn {
        let turns = app.default_global::<Self>();
        let mut line = turns.line.lock();
        let turn = line.is_lining_up.then(|| {
            let (given, turn) = oneshot::channel();
            line.waiting.push_back((path.to_path_buf(), given));
            turn
        });
        PendingTurn { turn }
    }

    /// Lets the documents that `open` opens stand in line, in the order in which it does, and lets the first of them be read.
    pub fn line_up<T>(app: &mut App, open: impl FnOnce(&mut App) -> T) -> T {
        let turns = app.default_global::<Self>().clone();
        let mut earlier = {
            let mut line = turns.line.lock();
            line.is_lining_up = true;
            mem::take(&mut line.waiting)
        };
        let opened = open(app);
        let first = {
            let mut line = turns.line.lock();
            line.is_lining_up = false;
            let first = line.waiting.pop_front().map(|(_, given)| (given, line.count(true)));
            line.waiting.append(&mut earlier);
            first
        };
        if let Some((given, number)) = first {
            turns.send(given, number);
        }
        opened
    }

    /// Lets the document at `path` be read now if it stands in line, because it is the one on screen.
    pub(crate) fn read_next(app: &App, path: &Path) {
        let Some(turns) = app.try_global::<Self>() else { return };
        let chosen = {
            let mut line = turns.line.lock();
            let place = line.waiting.iter().position(|(waiting, _)| waiting == path);
            place.and_then(|place| line.waiting.remove(place)).map(|(_, given)| (given, line.count(true)))
        };
        if let Some((given, number)) = chosen {
            turns.send(given, number);
        }
    }

    /// Gives turns to those next in line until enough documents are being read.
    fn give(&self) {
        loop {
            let (given, number) = {
                let mut line = self.line.lock();
                // The documents that were closed meanwhile need no turn.
                line.waiting.retain(|(_, given)| !given.is_canceled());
                if line.awaited.is_some() || line.reading >= READ_AT_ONCE {
                    return;
                }
                let Some((_, given)) = line.waiting.pop_front() else { return };
                (given, line.count(false))
            };
            self.send(given, number);
        }
    }

    /// Sends a turn, which was counted already, where `given` leads. When nobody waits there any more, it is over at once.
    fn send(&self, given: oneshot::Sender<ReadingTurn>, number: u64) {
        if given.send(ReadingTurn { line: Some(self.clone()), number }).is_err() {
            tracing::debug!("a document was closed right before its turn to be read");
        }
    }
}

impl PendingTurn {
    /// Returns whether the document stands in line with others, so that it may be shown much later or never.
    pub const fn is_in_line(&self) -> bool {
        self.turn.is_some()
    }

    /// Waits until the file may be read.
    pub async fn begin(self) -> ReadingTurn {
        let at_once = ReadingTurn { line: None, number: 0 };
        match self.turn {
            Some(turn) => turn.await.unwrap_or(at_once),
            None => at_once,
        }
    }
}

impl Drop for ReadingTurn {
    fn drop(&mut self) {
        if let Some(turns) = self.line.take() {
            {
                let mut line = turns.line.lock();
                line.reading = line.reading.saturating_sub(1);
                line.awaited = line.awaited.filter(|awaited| *awaited != self.number);
            }
            turns.give();
        }
    }
}
