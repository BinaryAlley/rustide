//! The [`HiddenConsole`] type.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    io::{self, PipeWriter, Read as _, Write as _},
    os::windows::{
        ffi::OsStrExt as _,
        io::{AsHandle as _, AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    },
    path::Path,
    ptr,
    sync::Arc,
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON},
        Threading::{
            CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
            InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
            TerminateProcess, UpdateProcThreadAttribute,
        },
    },
};

use crate::handle_wait::wait_for_handle;

/// How many characters a line of the console has, and how many lines it shows.
const SIZE: COORD = COORD { X: 100, Y: 30 };

/// A console without a window, in which one program runs. The test types in place of the user, and can close the console as a user closes its window. The
/// program and everything else in the console ends with it.
#[derive(Debug)]
pub struct HiddenConsole {
    /// The console, until it was closed.
    console: Option<HPCON>,
    /// Where the keys go.
    keys: PipeWriter,
    /// The program.
    process: OwnedHandle,
    /// The number of the program's process.
    process_id: u32,
    /// What the console has told to draw so far, with the sequences for colors, places and titles.
    drawn: Arc<Mutex<Vec<u8>>>,
}

impl HiddenConsole {
    /// Runs `program` with `arguments`, none of which has a space or a quotation mark, in a new console. It gets `variables` besides those of this process.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when there is no such console or the program cannot be started.
    pub fn start(program: &Path, arguments: &[&str], variables: &BTreeMap<String, String>) -> io::Result<Self> {
        let (console_keys, keys) = io::pipe()?;
        let (mut picture, console_picture) = io::pipe()?;
        let console = create_console(console_keys.as_raw_handle(), console_picture.as_raw_handle())?;
        let started = start_program(console, program, arguments, variables);
        let (process, process_id) = started.inspect_err(|_| close_console(console))?;
        // The console has ends of its own, and the picture ends only when nobody else has one.
        drop((console_keys, console_picture));
        let drawn = Arc::new(Mutex::new(Vec::new()));
        let all_drawn = Arc::clone(&drawn);
        thread::Builder::new().name("hidden console".to_owned()).spawn(move || {
            let mut piece = [0; 4_096];
            while let Ok(count) = picture.read(&mut piece)
                && count > 0
            {
                all_drawn.lock().extend(piece.iter().take(count));
            }
        })?;
        Ok(Self { console: Some(console), keys, process, process_id, drawn })
    }

    /// Returns the number of the program's process.
    pub const fn process_id(&self) -> u32 {
        self.process_id
    }

    /// Presses the keys that type `text`. `\r` is Enter, and `\u{3}` is Ctrl+C.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the console takes no keys any more.
    pub fn type_keys(&mut self, text: &str) -> io::Result<()> {
        self.keys.write_all(text.as_bytes())
    }

    /// Returns everything that the console has told to draw so far.
    pub fn drawn(&self) -> String {
        String::from_utf8_lossy(&self.drawn.lock()).into_owned()
    }

    /// Closes the console, as a user does with the button of its window.
    pub fn close(&mut self) {
        if let Some(console) = self.console.take() {
            close_console(console);
        }
    }

    /// Waits at most for `limit` until the program has ended, and returns its exit code, or `None` when it still runs.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    #[expect(unsafe_code, reason = "asking how a program ended is a call into kernel32, which Rust can only make as unsafe code")]
    pub fn wait(&self, limit: Duration) -> io::Result<Option<u32>> {
        if !wait_for_handle(self.process.as_handle(), u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1))? {
            return Ok(None);
        }
        let mut exit_code = 0;
        // SAFETY: `self` owns the process, and `exit_code` is writable.
        let is_told = unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &raw mut exit_code) };
        if is_told == 0 { Err(io::Error::last_os_error()) } else { Ok(Some(exit_code)) }
    }

    /// Ends the program by force, as when it crashes. The console stays as long as another program is in it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot.
    #[expect(unsafe_code, reason = "ending a program is a call into kernel32, which Rust can only make as unsafe code")]
    pub fn end_program(&self) -> io::Result<()> {
        // SAFETY: `self` owns the process, so it stays open during the call, which touches no memory of ours.
        let is_done = unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

impl Drop for HiddenConsole {
    fn drop(&mut self) {
        if let Err(error) = self.end_program() {
            tracing::debug!(%error, "the program of a hidden console has ended already");
        }
        self.close();
    }
}

/// Creates a console that takes its keys from `keys` and draws into `picture`.
#[expect(unsafe_code, reason = "creating a console without a window is a call into kernel32, which Rust can only make as unsafe code")]
fn create_console(keys: HANDLE, picture: HANDLE) -> io::Result<HPCON> {
    let mut console = 0;
    // SAFETY: Both pipes are open during the call, and `console` is writable.
    let result = unsafe { CreatePseudoConsole(SIZE, keys, picture, 0, &raw mut console) };
    if result < 0 { Err(io::Error::from_raw_os_error(result)) } else { Ok(console) }
}

/// Closes `console`. Every program in it is told that its window was closed.
#[expect(unsafe_code, reason = "closing a console without a window is a call into kernel32, which Rust can only make as unsafe code")]
fn close_console(console: HPCON) {
    // SAFETY: The console was created here and is closed once, because whoever has it gives it away with this call.
    unsafe {
        ClosePseudoConsole(console);
    }
}

/// Starts `program` in `console`, and returns its process with its number.
#[expect(unsafe_code, reason = "starting a program in a certain console is a call into kernel32, which Rust can only make as unsafe code")]
fn start_program(console: HPCON, program: &Path, arguments: &[&str], variables: &BTreeMap<String, String>) -> io::Result<(OwnedHandle, u32)> {
    let mut command: Vec<u16> = format!("\"{}\" {}", program.display(), arguments.join(" ")).encode_utf16().chain([0]).collect();
    let environment = environment_with(variables);
    let mut attributes = ConsoleAttribute::new(console)?;
    let mut startup = STARTUPINFOEXW { lpAttributeList: attributes.memory.as_mut_ptr().cast(), ..Default::default() };
    startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>()).map_err(io::Error::other)?;
    // Without this the program gets the standard streams of the test in place of those of the console.
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [startup.StartupInfo.hStdInput, startup.StartupInfo.hStdOutput, startup.StartupInfo.hStdError] = [INVALID_HANDLE_VALUE; 3];
    let mut started = PROCESS_INFORMATION::default();
    let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT;
    let (none, no_folder) = (ptr::null(), ptr::null());
    // SAFETY: `command` ends with a zero and is writable, `environment` ends with two zeros, `startup` says how long it is and has an attribute that lives as
    // long as the call, `started` is writable, and everything else may be null.
    let is_started = unsafe {
        let startup = (&raw const startup).cast();
        CreateProcessW(ptr::null(), command.as_mut_ptr(), none, none, 0, flags, environment.as_ptr().cast(), no_folder, startup, &raw mut started)
    };
    if is_started == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just created, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    drop(unsafe { OwnedHandle::from_raw_handle(started.hThread) });
    // SAFETY: The handle was just created, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok((unsafe { OwnedHandle::from_raw_handle(started.hProcess) }, started.dwProcessId))
}

/// The variables of this process with `variables` in place of those of the same names, as the operating system takes them.
fn environment_with(variables: &BTreeMap<String, String>) -> Vec<u16> {
    let is_replaced = |name: &OsString| name.to_str().is_some_and(|name| variables.keys().any(|other| other.eq_ignore_ascii_case(name)));
    let kept = env::vars_os().filter(|(name, _)| !is_replaced(name));
    let added = variables.iter().map(|(name, value)| (OsString::from(name), OsString::from(value)));
    let mut units = Vec::new();
    for (name, value) in kept.chain(added) {
        units.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
    }
    units.push(0);
    units
}

/// What tells the operating system in which console a program starts.
struct ConsoleAttribute {
    /// The memory of the list of attributes, aligned to what is in it.
    memory: Vec<usize>,
}

impl ConsoleAttribute {
    /// Creates the attribute for `console`.
    #[expect(unsafe_code, reason = "a list of attributes is made by calls into kernel32, which Rust can only make as unsafe code")]
    fn new(console: HPCON) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: Without a list the call only says how long one is, for which it fails.
        unsafe {
            InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &raw mut size);
        }
        let mut memory = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: `memory` is writable for `size` bytes.
        if unsafe { InitializeProcThreadAttributeList(memory.as_mut_ptr().cast(), 1, 0, &raw mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut attribute = Self { memory };
        let (list, name) = (attribute.memory.as_mut_ptr().cast(), usize::try_from(PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE).map_err(io::Error::other)?);
        let value = ptr::without_provenance(console.cast_unsigned());
        // SAFETY: The list was just made and has room for one attribute. The value of this one is the console itself, not a pointer to it.
        let is_set = unsafe { UpdateProcThreadAttribute(list, 0, name, value, size_of::<HPCON>(), ptr::null_mut(), ptr::null()) };
        if is_set == 0 { Err(io::Error::last_os_error()) } else { Ok(attribute) }
    }
}

impl Drop for ConsoleAttribute {
    #[expect(unsafe_code, reason = "a list of attributes is given up by a call into kernel32, which Rust can only make as unsafe code")]
    fn drop(&mut self) {
        // SAFETY: The list was made when this value was, and nobody uses it any more.
        unsafe {
            DeleteProcThreadAttributeList(self.memory.as_mut_ptr().cast());
        }
    }
}
