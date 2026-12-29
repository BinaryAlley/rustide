//! Listens to which objects of a running .NET program survive each collection, as the Memory Profiler does, to measure what that costs the program
//! (MEMPROF-132). How to use it is described in `perf/README.md`.

use std::{
    env,
    error::Error,
    io::{self, Write as _},
    sync::mpsc,
    time::{Duration, Instant},
};

use rustide_process_diagnostics::{SessionClock, SurvivalEvent, SurvivalWatch};

/// Listens to the process whose number is the first argument for as many seconds as the second one says, and prints what was told.
fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let process_id = arguments.next().ok_or("the number of the process is missing")?.parse()?;
    let limit = Duration::from_secs(arguments.next().ok_or("the number of seconds is missing")?.parse()?);
    let (sender, receiver) = mpsc::channel();
    // Nobody listens any more once this has printed its last line.
    let _watch = SurvivalWatch::start(process_id, &SessionClock::start(), move |event| drop(sender.send(event)));
    let (mut output, start) = (io::stdout(), Instant::now());
    let (mut collection_count, mut stretch_count) = (0_u64, 0_usize);
    while let Ok(event) = receiver.recv_timeout(limit.saturating_sub(start.elapsed())) {
        match event {
            SurvivalEvent::Listening => writeln!(output, "listening")?,
            SurvivalEvent::Collected(collection) => {
                collection_count += 1;
                stretch_count += collection.survivors.len();
            }
            SurvivalEvent::Ended(error) => {
                writeln!(output, "ended after {:.1?}: {error}", start.elapsed())?;
                break;
            }
        }
    }
    writeln!(output, "{collection_count} collections with {stretch_count} surviving stretches")?;
    Ok(())
}
