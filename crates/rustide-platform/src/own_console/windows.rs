//! The console of this process on Windows, as [`OwnConsole`](crate::OwnConsole) describes it.

use std::{
    fs::File,
    io::{self, Read as _},
    os::windows::io::AsRawHandle as _,
    ptr,
};

use windows_sys::{
    Win32::{
        Foundation::ERROR_OPERATION_ABORTED,
        System::Console::{
            CHAR_INFO, COMMON_LVB_TRAILING_BYTE, CONSOLE_SCREEN_BUFFER_INFO, COORD, CTRL_BREAK_EVENT, CTRL_C_EVENT, ENABLE_ECHO_INPUT, ENABLE_EXTENDED_FLAGS,
            ENABLE_INSERT_MODE, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, ENABLE_PROCESSED_OUTPUT, ENABLE_QUICK_EDIT_MODE, ENABLE_WRAP_AT_EOL_OUTPUT,
            FlushConsoleInputBuffer, GetConsoleScreenBufferInfo, ReadConsoleOutputW, SMALL_RECT, SetConsoleCtrlHandler, SetConsoleMode, SetConsoleTitleW,
            WriteConsoleW,
        },
    },
    core::BOOL,
};

use crate::console_window::open_console;

/// How a console reads when nobody has changed it.
const USUAL_INPUT: u32 = ENABLE_PROCESSED_INPUT | ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_INSERT_MODE | ENABLE_QUICK_EDIT_MODE | ENABLE_EXTENDED_FLAGS;

/// How a console writes when nobody has changed it.
const USUAL_OUTPUT: u32 = ENABLE_PROCESSED_OUTPUT | ENABLE_WRAP_AT_EOL_OUTPUT;

/// Keeps Ctrl+C and Ctrl+Break from ending this process.
///
/// # Errors
///
/// Returns the operating system's error when it refuses, and when there is no console.
#[expect(unsafe_code, reason = "taking the keys that end a program is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn ignore_breaks() -> io::Result<()> {
    open_console()?;
    // SAFETY: `take_break` is there as long as the process is, and may be called on any thread.
    check(unsafe { SetConsoleCtrlHandler(Some(take_break), 1) })
}

/// Tells the operating system that `event` is dealt with when it is Ctrl+C or Ctrl+Break. For everything else, such as that the window is closed, the usual
/// happens.
#[expect(unsafe_code, reason = "the operating system calls this function, and its type says that such a function is unsafe")]
unsafe extern "system" fn take_break(event: u32) -> BOOL {
    BOOL::from(matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT))
}

/// Gives the console the title `title`.
///
/// # Errors
///
/// Returns the operating system's error when it refuses.
#[expect(unsafe_code, reason = "changing the title of a console is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn set_title(title: &str) -> io::Result<()> {
    let units: Vec<u16> = title.encode_utf16().filter(|unit| *unit != 0).chain([0]).collect();
    // SAFETY: `units` ends with a zero and lives during the call.
    check(unsafe { SetConsoleTitleW(units.as_ptr()) })
}

/// Returns the lines that the console shows.
///
/// # Errors
///
/// Returns the operating system's error when the console cannot be read.
#[expect(unsafe_code, reason = "asking for the size of a console is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn visible_lines() -> io::Result<Vec<String>> {
    // Opened anew each time, because the name leads to the screen that is shown at the moment.
    let (_, output) = open_console()?;
    let mut screen = CONSOLE_SCREEN_BUFFER_INFO::default();
    // SAFETY: The console is open during the call, and `screen` is writable.
    check(unsafe { GetConsoleScreenBufferInfo(output.as_raw_handle(), &raw mut screen) })?;
    let window = screen.srWindow;
    (window.Top..=window.Bottom).map(|row| read_row(&output, SMALL_RECT { Top: row, Bottom: row, ..window })).collect()
}

/// Returns the text of `row`, which is one row of the screen that `output` writes to.
#[expect(unsafe_code, reason = "reading the cells of a console is a call into kernel32, which Rust can only make as unsafe code")]
fn read_row(output: &File, mut row: SMALL_RECT) -> io::Result<String> {
    let width = row.Right.saturating_sub(row.Left).saturating_add(1).max(0);
    let mut cells = vec![CHAR_INFO::default(); usize::from(width.unsigned_abs())];
    let (size, begin) = (COORD { X: width, Y: 1 }, COORD { X: 0, Y: 0 });
    // SAFETY: The console is open during the call, `cells` is writable for a row of `width` cells, and `row` is writable.
    check(unsafe { ReadConsoleOutputW(output.as_raw_handle(), cells.as_mut_ptr(), size, begin, &raw mut row) })?;
    // A character that is two cells wide is in both of them.
    let own_cells = cells.iter().filter(|cell| cell.Attributes & COMMON_LVB_TRAILING_BYTE == 0);
    // SAFETY: The call fills in the characters as UTF-16, and every bit pattern is a valid number.
    let units: Vec<u16> = own_cells.map(|cell| unsafe { cell.Char.UnicodeChar }).collect();
    Ok(String::from_utf16_lossy(&units))
}

/// Makes the console read and write as usual again, writes `text`, and forgets the keys that were typed before.
///
/// # Errors
///
/// Returns the operating system's error when the console does not take it.
#[expect(unsafe_code, reason = "changing how a console works is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn ask(text: &str) -> io::Result<()> {
    let (input, output) = open_console()?;
    // SAFETY: The console is open during the call, which touches no memory of ours.
    check(unsafe { SetConsoleMode(input.as_raw_handle(), USUAL_INPUT) })?;
    // SAFETY: The console is open during the call, which touches no memory of ours.
    check(unsafe { SetConsoleMode(output.as_raw_handle(), USUAL_OUTPUT) })?;
    let units: Vec<u16> = text.encode_utf16().collect();
    let (length, mut written) = (u32::try_from(units.len()).map_err(io::Error::other)?, 0);
    // Not as bytes, which the console would take for text in the code page that a program has chosen.
    // SAFETY: The console is open during the call, `units` has `length` units, `written` is writable, and the last value has to be null.
    check(unsafe { WriteConsoleW(output.as_raw_handle(), units.as_ptr(), length, &raw mut written, ptr::null()) })?;
    // SAFETY: The console is open during the call, which touches no memory of ours.
    check(unsafe { FlushConsoleInputBuffer(input.as_raw_handle()) })
}

/// Waits until the user has pressed Enter.
///
/// # Errors
///
/// Returns the operating system's error when the console cannot be read.
pub(crate) fn wait_for_enter() -> io::Result<()> {
    let (mut input, _) = open_console()?;
    let mut typed = [0; 256];
    loop {
        match input.read(&mut typed) {
            Ok(count) if typed.iter().take(count).any(|byte| *byte == b'\n') => return Ok(()),
            // Ctrl+C ends the call without a line, and what is longer than the buffer comes in pieces.
            Ok(_) => {}
            Err(error) if error.raw_os_error().map(i32::cast_unsigned) == Some(ERROR_OPERATION_ABORTED) => {}
            Err(error) => return Err(error),
        }
    }
}

/// Turns the `result` of a Windows function, which is 0 when the function failed, into a [`Result`].
fn check(result: BOOL) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}
