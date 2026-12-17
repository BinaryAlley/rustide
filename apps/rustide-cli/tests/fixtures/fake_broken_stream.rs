//! The [`FakeBrokenStream`] type.

use std::io::{self, Read, Write};

/// An input and output whose every read, write and flush fails, as a closed pipe would.
#[derive(Debug, Default)]
pub struct FakeBrokenStream;

impl Read for FakeBrokenStream {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "the fake stream is broken"))
    }
}

impl Write for FakeBrokenStream {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "the fake stream is broken"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "the fake stream is broken"))
    }
}
