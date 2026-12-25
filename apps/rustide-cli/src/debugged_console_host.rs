//! The console host of a program that the debugger starts: `rustide-cli console --debugged`. It has the window that the program moves into, tells Rustide what
//! the window shows, and keeps it open when the program has ended (DEBUGRUN-140 to DEBUGRUN-149).

use std::{
    env, io,
    path::Path,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rustide_debug_console::{
    CONSOLE_PIPE_VARIABLE, CONSOLE_PROTOCOL_VERSION, CONSOLE_SECRET_VARIABLE, ConsoleScreen, ConsoleSecret, MAXIMUM_MESSAGE_LENGTH, MessageFromConsole,
    MessageToConsoleHost,
};
use rustide_platform::{LocalConnection, OwnConsole};

/// How long the host waits for a message before it looks at the console again. So a screen is sent at most ten times a second (DEBUGRUN-147).
const SCREEN_TURN: Duration = Duration::from_millis(100);

/// How long the host tries to connect, and how long Rustide may take to take one message.
const PATIENCE: Duration = Duration::from_secs(10);

/// How long the host waits before it tries to connect again.
const CONNECTION_PAUSE: Duration = Duration::from_millis(10);

/// The option that closes the window by itself, as its page calls it (OPTDEBUG-033).
const CLOSING_OPTION: &str = "Automatically close the console when debugging stops";

/// Keeps the console of this process for a debugged program until Rustide lets go of it, or until the user has pressed a key when the program has ended.
///
/// # Errors
///
/// Returns why that was not possible: Rustide has not started this process, there is no console, or the connection has failed.
pub(crate) fn run_debugged_console_host() -> io::Result<()> {
    let (Some(pipe), Ok(secret)) = (env::var_os(CONSOLE_PIPE_VARIABLE), env::var(CONSOLE_SECRET_VARIABLE)) else {
        return Err(io::Error::other("only Rustide can start the console host of a debugged program"));
    };
    // The console has to be there before Rustide hears of the host, because the program joins it from then on.
    OwnConsole::take()?;
    let mut host = DebuggedConsoleHost { connection: connect(Path::new(&pipe))?, shown: ConsoleScreen::default(), process_id: None, key: None };
    host.send(&MessageFromConsole::Hello { version: CONSOLE_PROTOCOL_VERSION, secret: ConsoleSecret::new(secret) })?;
    host.run()
}

/// Connects to the pipe at `path`, also when it has no room for another connection at first.
fn connect(path: &Path) -> io::Result<LocalConnection> {
    let begin = Instant::now();
    loop {
        match LocalConnection::open(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound && begin.elapsed() < PATIENCE => thread::park_timeout(CONNECTION_PAUSE),
            result => return result,
        }
    }
}

/// The console host while its window is open.
struct DebuggedConsoleHost {
    /// The connection to Rustide.
    connection: LocalConnection,
    /// What Rustide was told that the window shows.
    shown: ConsoleScreen,
    /// The number of the program's process, once Rustide has told it.
    process_id: Option<u32>,
    /// Ends when the user has pressed a key, once the program has ended.
    key: Option<JoinHandle<io::Result<()>>>,
}

impl DebuggedConsoleHost {
    /// Does what Rustide says and tells it what the window shows, until the window is to close.
    fn run(&mut self) -> io::Result<()> {
        let mut line = Vec::new();
        let mut piece = [0; 4_096];
        loop {
            match self.connection.read(&mut piece, SCREEN_TURN) {
                Ok(0) => return Ok(()),
                Ok(count) => {
                    for byte in piece.iter().take(count) {
                        if *byte != b'\n' {
                            line.push(*byte);
                        } else if self.obey(serde_json::from_slice(&line)?)? == NextStep::Close {
                            return Ok(());
                        } else {
                            line.clear();
                        }
                    }
                    if line.len() > MAXIMUM_MESSAGE_LENGTH {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {}
                Err(error) => return Err(error),
            }
            if self.key.as_ref().is_some_and(JoinHandle::is_finished) {
                return Ok(());
            }
            self.send_screen()?;
        }
    }

    /// Does what `message` says, and returns what follows.
    fn obey(&mut self, message: MessageToConsoleHost) -> io::Result<NextStep> {
        match message {
            MessageToConsoleHost::Welcome { version, .. } if version != CONSOLE_PROTOCOL_VERSION => Err(io::ErrorKind::InvalidData.into()),
            MessageToConsoleHost::Welcome { title, .. } => {
                OwnConsole::set_title(&title)?;
                Ok(NextStep::GoOn)
            }
            MessageToConsoleHost::Ended { closes: true, .. } => Ok(NextStep::Close),
            MessageToConsoleHost::Ended { exit_code, .. } => {
                OwnConsole::ask(&closing_words(self.process_id, exit_code))?;
                self.key = Some(thread::Builder::new().name("key".to_owned()).spawn(OwnConsole::wait_for_key)?);
                Ok(NextStep::GoOn)
            }
            MessageToConsoleHost::Running { process_id } => {
                self.process_id = Some(process_id);
                Ok(NextStep::GoOn)
            }
        }
    }

    /// Tells Rustide what the window shows, unless it knows.
    fn send_screen(&mut self) -> io::Result<()> {
        // A console that cannot be read at the moment, such as while its size changes, is read again soon.
        let Ok(lines) = OwnConsole::visible_lines() else { return Ok(()) };
        // Cleaned here already, so that no message is longer than Rustide takes.
        let screen = ConsoleScreen::from_lines(lines);
        if screen == self.shown {
            return Ok(());
        }
        self.send(&MessageFromConsole::Screen { lines: screen.lines().to_vec() })?;
        self.shown = screen;
        Ok(())
    }

    /// Sends `message` as one line.
    fn send(&mut self, message: &MessageFromConsole) -> io::Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        self.connection.write_all(&line, PATIENCE)
    }
}

/// What a console host does after a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextStep {
    /// Its window stays open.
    GoOn,
    /// Its window closes at once.
    Close,
}

/// Returns what the window says below what the program wrote, once the program has ended (DEBUGRUN-142): the number of its process and its exit code, as far as
/// they are known, the option that closes the window by itself, and what closes it now.
fn closing_words(process_id: Option<u32>, exit_code: Option<i64>) -> String {
    let process = process_id.map_or_else(String::new, |number| format!(" (process {number})"));
    let code = exit_code.map_or_else(String::new, |number| {
        // Windows has 32 bits for it, which are read as a number with a sign or without one.
        let digits = i32::try_from(number).map_or_else(|_| format!("{number:#x}"), |signed| format!("{signed:#x}"));
        format!(" with exit code {number} ({digits})")
    });
    format!(
        "\nThe program{process} has ended{code}.\nTo have this window close by itself, turn on \"{CLOSING_OPTION}\"\nin Tools > Options > Debugging > General.\n\
         Any key closes this window.\n"
    )
}

#[cfg(test)]
#[path = "../tests/unit/debugged_console_host.rs"]
mod tests;
