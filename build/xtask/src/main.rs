//! Runs one of the repository's development tasks: `cargo xtask <task>`.

use std::{
    env,
    io::{self, Write},
};

use anyhow::Context;
use xtask::run_command_line;

/// Runs the task that the command line names, with the cargo that started this program.
fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let report = run_command_line(&arguments, &cargo)?;
    writeln!(io::stdout(), "{report}").context("writing the result")?;
    Ok(())
}
