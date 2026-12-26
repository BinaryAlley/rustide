//! Hostile-input and order tests of what the real `rustide-cli console --debugged` is told (DEBUGRUN-147, DEBUGRUN-148): the test takes the place of Rustide at
//! the other end of the pipe, and says also what Rustide never says. The host runs in a console without a window.

use std::{collections::BTreeMap, io, path::PathBuf, process, thread, time::Duration};

use rustide_debug_console::{CONSOLE_COMMAND, CONSOLE_PIPE_VARIABLE, CONSOLE_SECRET_VARIABLE, DEBUGGED_FLAG};
use rustide_platform::{LocalConnection, LocalListener, fixtures::HiddenConsole};

use crate::{debugged_console::PATIENCE, rustide_cli_program::rustide_cli};

/// How long a host gets to close after something wrong. One that stays open is found only when this is over.
const CLOSING_LIMIT: Duration = Duration::from_secs(20);

/// The exit code of a host that has done all that it was told.
const DONE: Option<u32> = Some(0);

/// The exit code of a host that has given up.
const GIVEN_UP: Option<u32> = Some(2);

/// The answer to the greeting.
const WELCOME: &str = "{\"type\":\"welcome\",\"version\":1,\"title\":\"Shop.exe\"}\n";

/// The process of the program.
const RUNNING: &str = "{\"type\":\"running\",\"processId\":4711}\n";

/// The end after which the window waits for a key.
const ENDED: &str = "{\"type\":\"ended\",\"exitCode\":3,\"closes\":false}\n";

/// The end with which the window closes. A host that reads on after something wrong ends with [`DONE`] because of it.
const ENDED_AND_CLOSES: &str = "{\"type\":\"ended\",\"exitCode\":3,\"closes\":true}\n";

/// The real host, and Rustide's end of its connection in the hands of the test.
struct PlayedRustide {
    /// The console, in which the host is the only program.
    console: HiddenConsole,
    /// The connection, through which the host has greeted.
    connection: LocalConnection,
}

impl PlayedRustide {
    /// Starts the host, which connects to a pipe called after `name`, and waits until it has greeted. It gets no answer yet.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error, also when the host does not greet in time.
    fn start(name: &str) -> io::Result<Self> {
        let mut listener = LocalListener::start(&format!("rustide-test-{}-{name}", process::id()))?;
        let variables = BTreeMap::from([
            (CONSOLE_PIPE_VARIABLE.to_owned(), listener.path().to_string_lossy().into_owned()),
            (CONSOLE_SECRET_VARIABLE.to_owned(), "a secret that the test does not check".to_owned()),
        ]);
        let host = PathBuf::from(rustide_cli().get_program());
        let console = HiddenConsole::start(&host, &[CONSOLE_COMMAND, DEBUGGED_FLAG], &variables)?;
        let mut connection = listener.accept(PATIENCE)?;
        let mut greeting = Vec::new();
        let mut piece = [0; 512];
        while !greeting.contains(&b'\n') {
            let count = connection.read(&mut piece, PATIENCE)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            greeting.extend(piece.iter().take(count));
        }
        Ok(Self { console, connection })
    }

    /// Tells the host `text`.
    fn tell(&mut self, text: &str) -> io::Result<()> {
        self.connection.write_all(text.as_bytes(), PATIENCE)
    }
}

/// Covers DEBUGRUN-147: what comes in its order is taken, however it is cut and also when nothing of the process is known. The window closes with the
/// connection, whatever was said before.
#[test]
fn main_when_rustide_keeps_the_order_should_do_as_it_is_told() {
    let whole = [WELCOME, RUNNING, ENDED_AND_CLOSES].concat();
    let (beginning, rest) = whole.split_at(WELCOME.len() + RUNNING.len() / 2);
    let cases: [(&str, Vec<&str>); 5] = [
        ("at once", vec![&whole]),
        ("cut in the middle", vec![beginning, rest]),
        ("no process", vec![WELCOME, ENDED_AND_CLOSES]),
        ("no end", vec![WELCOME, RUNNING]),
        ("a key is waited for", vec![WELCOME, RUNNING, ENDED]),
    ];
    for (number, (case, pieces)) in cases.into_iter().enumerate() {
        // Arrange
        let mut rustide = PlayedRustide::start(&format!("order-{number}")).expect("the host greets");

        // Act
        for piece in &pieces {
            rustide.tell(piece).expect("the host reads");
            thread::park_timeout(Duration::from_millis(20));
        }
        let PlayedRustide { console, connection } = rustide;
        let kept = pieces.concat().contains(ENDED_AND_CLOSES).then_some(connection);
        let exit = console.wait(PATIENCE).expect("the host can be asked");

        // Assert
        assert_eq!(exit, DONE, "case: {case}");
        drop(kept);
    }
}

/// Covers DEBUGRUN-148 with DEBUGRUN-147: the host gives up at the first message that is out of its order, comes a second time or is none, and reads nothing
/// after it.
#[test]
fn main_when_rustide_breaks_a_rule_should_give_up_and_close() {
    // Arrange
    let running_with = |fields: &str| format!("{WELCOME}{{\"type\":\"running\",{fields}}}\n{ENDED_AND_CLOSES}");
    let cases = [
        ("the process before the answer to the greeting", [RUNNING, WELCOME, ENDED_AND_CLOSES].concat()),
        ("the end before the answer to the greeting", ENDED_AND_CLOSES.to_owned()),
        ("a second answer to the greeting", [WELCOME, WELCOME, ENDED_AND_CLOSES].concat()),
        ("the process twice", [WELCOME, RUNNING, RUNNING, ENDED_AND_CLOSES].concat()),
        ("another process", [WELCOME, RUNNING, "{\"type\":\"running\",\"processId\":4712}\n", ENDED_AND_CLOSES].concat()),
        ("the process after the end", [WELCOME, ENDED, RUNNING].concat()),
        ("the process twice, with the end between", [WELCOME, RUNNING, ENDED, RUNNING].concat()),
        ("the end twice", [WELCOME, RUNNING, ENDED, ENDED].concat()),
        ("a message of the host", [WELCOME, "{\"type\":\"screen\",\"lines\":[]}\n", ENDED_AND_CLOSES].concat()),
        ("a negative number", running_with("\"processId\":-1")),
        ("a number of more than 32 bits", running_with("\"processId\":4294967296")),
        ("a text for a number", running_with("\"processId\":\"4711\"")),
        ("no number", running_with("\"processId\":null")),
        ("an unknown field", running_with("\"processId\":4711,\"name\":\"Shop\"")),
    ];
    let mut wrong = Vec::new();

    for (number, (case, text)) in cases.into_iter().enumerate() {
        let mut rustide = PlayedRustide::start(&format!("wrong-{number}")).expect("the host greets");

        // Act
        rustide.tell(&text).expect("the host reads");
        let exit = rustide.console.wait(CLOSING_LIMIT).expect("the host can be asked");
        if exit != GIVEN_UP {
            wrong.push((case, exit));
        }
    }

    // Assert
    assert!(wrong.is_empty(), "the host did not give up, but ended with (or `None`, stayed open): {wrong:#?}");
}
