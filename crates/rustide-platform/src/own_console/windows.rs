//! The console of this process on Windows, as [`OwnConsole`](crate::OwnConsole) describes it.

use std::{fs::File, io, os::windows::io::AsRawHandle as _, ptr};

use windows_sys::{
    Win32::{
        System::Console::{
            CHAR_INFO, COMMON_LVB_TRAILING_BYTE, CONSOLE_SCREEN_BUFFER_INFO, COORD, CTRL_BREAK_EVENT, CTRL_C_EVENT, ENABLE_EXTENDED_FLAGS,
            ENABLE_PROCESSED_OUTPUT, ENABLE_QUICK_EDIT_MODE, ENABLE_WRAP_AT_EOL_OUTPUT, FlushConsoleInputBuffer, GetConsoleScreenBufferInfo, INPUT_RECORD,
            KEY_EVENT, ReadConsoleInputW, ReadConsoleOutputW, SMALL_RECT, SetConsoleCtrlHandler, SetConsoleMode, SetConsoleTitleW, WriteConsoleW,
        },
        UI::Input::KeyboardAndMouse::{
            VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NUMLOCK, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
            VK_SCROLL, VK_SHIFT,
        },
    },
    core::BOOL,
};

use crate::console_window::open_console;

/// How a console reads single keys, Ctrl+C among them. The user can still mark and copy text with the mouse.
const KEY_INPUT: u32 = ENABLE_QUICK_EDIT_MODE | ENABLE_EXTENDED_FLAGS;

/// The keys that only change what other keys do.
const CHANGING_KEYS: [VIRTUAL_KEY; 14] =
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL];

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

/// Makes the console write as usual again and read single keys, writes `text`, and forgets the keys that were typed before.
///
/// # Errors
///
/// Returns the operating system's error when the console does not take it.
#[expect(unsafe_code, reason = "changing how a console works is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn ask(text: &str) -> io::Result<()> {
    let (input, output) = open_console()?;
    // SAFETY: The console is open during the call, which touches no memory of ours.
    check(unsafe { SetConsoleMode(input.as_raw_handle(), KEY_INPUT) })?;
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

/// Waits until the user has pressed a key.
///
/// # Errors
///
/// Returns the operating system's error when the console cannot be read.
#[expect(unsafe_code, reason = "reading single keys of a console is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn wait_for_key() -> io::Result<()> {
    let (input, _) = open_console()?;
    let (mut record, mut count) = (INPUT_RECORD::default(), 0);
    while !is_pressed_key(&record) {
        // SAFETY: The console is open during the call, `record` is writable for the one record that is asked for, and `count` is writable.
        check(unsafe { ReadConsoleInputW(input.as_raw_handle(), &raw mut record, 1, &raw mut count) })?;
    }
    Ok(())
}

/// Returns whether `record` says that a key was pressed, other than one that only changes what other keys do.
#[expect(unsafe_code, reason = "what a record of the console holds is a union, which Rust can only read as unsafe code")]
fn is_pressed_key(record: &INPUT_RECORD) -> bool {
    if u32::from(record.EventType) != KEY_EVENT {
        return false;
    }
    // SAFETY: The type of the record says that it holds a key.
    let key = unsafe { record.Event.KeyEvent };
    key.bKeyDown != 0 && !CHANGING_KEYS.contains(&key.wVirtualKeyCode)
}

/// Turns the `result` of a Windows function, which is 0 when the function failed, into a [`Result`].
fn check(result: BOOL) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(test)]
#[path = "../../tests/unit/own_console/windows.rs"]
mod tests;
