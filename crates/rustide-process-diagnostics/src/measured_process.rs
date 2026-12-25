//! The [`MeasuredProcess`] and [`RuntimeConnection`] traits, and the [`RunningProcess`] type.

use std::{fmt::Debug, io, time::Duration};

use rustide_platform::{LocalConnection, ProcessMeter, ProcessUsage, runtime_diagnostics_path};

/// A process whose numbers are collected.
pub(crate) trait MeasuredProcess: Debug + Send + Sync {
    /// Returns what the process uses now, or `None` when it has ended.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    fn usage(&self) -> io::Result<Option<ProcessUsage>>;

    /// Connects to the .NET runtime of the process. Never waits.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when no runtime listens or it takes no connection now.
    fn connect(&self) -> io::Result<Box<dyn RuntimeConnection>>;
}

/// A connection to the .NET runtime of a process. The methods are those of [`LocalConnection`].
pub(crate) trait RuntimeConnection: Debug + Send {
    /// Reads what has arrived into `buffer`, as [`LocalConnection::read`] does.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`LocalConnection::read`].
    fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize>;

    /// Writes all of `bytes`, as [`LocalConnection::write_all`] does.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`LocalConnection::write_all`].
    fn write_all(&mut self, bytes: &[u8], wait: Duration) -> io::Result<()>;
}

impl RuntimeConnection for LocalConnection {
    fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        Self::read(self, buffer, wait)
    }

    fn write_all(&mut self, bytes: &[u8], wait: Duration) -> io::Result<()> {
        Self::write_all(self, bytes, wait)
    }
}

/// A process of the operating system.
#[derive(Debug)]
pub(crate) struct RunningProcess {
    /// Its number.
    process_id: u32,
    /// What measures it, or why the operating system does not let it be measured.
    meter: Result<ProcessMeter, String>,
}

impl RunningProcess {
    /// Finds the process with the number `process_id`, or returns `None` when there is none, because it has ended already.
    pub(crate) fn find(process_id: u32) -> Option<Self> {
        match ProcessMeter::open(process_id) {
            Ok(meter) => Some(Self { process_id, meter: Ok(meter) }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => Some(Self { process_id, meter: Err(error.to_string()) }),
        }
    }
}

impl MeasuredProcess for RunningProcess {
    fn usage(&self) -> io::Result<Option<ProcessUsage>> {
        match &self.meter {
            Ok(meter) => meter.read(),
            Err(reason) => Err(io::Error::other(reason.clone())),
        }
    }

    fn connect(&self) -> io::Result<Box<dyn RuntimeConnection>> {
        let path = runtime_diagnostics_path(self.process_id).ok_or(io::ErrorKind::NotFound)?;
        Ok(Box::new(LocalConnection::open(&path)?))
    }
}
