//! Runs one of the repository's development tasks: `cargo xtask <task>`.

use std::{
    env,
    io::{self, Write},
};

use anyhow::Context;
use xtask::run_task;

/// Runs the task named by the first command-line argument, with the cargo that started this program.
fn main() -> anyhow::Result<()> {
    let task_name = env::args().nth(1);
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let report = run_task(task_name.as_deref(), &cargo)?;
    writeln!(io::stdout(), "{report}").context("writing the result")?;
    Ok(())
}
