//! Listens to what a running .NET program allocates, as the Memory Profiler does, to measure what that costs the program (MEMPROF-132). How to use it is
//! described in `perf/README.md`.

use std::{
    env,
    error::Error,
    io::{self, Write as _},
    sync::mpsc,
    time::{Duration, Instant},
};

use rustide_process_diagnostics::{AllocationEvent, AllocationWatch, SessionClock};

/// Listens to the process whose number is the first argument for as many seconds as the second one says, and prints what was told.
fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let process_id = arguments.next().ok_or("the number of the process is missing")?.parse()?;
    let limit = Duration::from_secs(arguments.next().ok_or("the number of seconds is missing")?.parse()?);
    let (sender, receiver) = mpsc::channel();
    let _watch = AllocationWatch::start(process_id, &SessionClock::start(), move |event| {
        // Nobody listens any more once this has printed its last line. The methods are asked for once, as for a program whose methods are all known.
        drop(sender.send(event));
        false
    });
    let (mut output, start) = (io::stdout(), Instant::now());
    let (mut sample_count, mut call_count, mut method_count, mut lost_count) = (0, 0, 0, 0_u64);
    while let Ok(event) = receiver.recv_timeout(limit.saturating_sub(start.elapsed())) {
        match event {
            AllocationEvent::Listening => writeln!(output, "listening")?,
            AllocationEvent::ChosenAtRandom => {
                writeln!(output, "the runtime chooses its samples at random")?;
                (sample_count, call_count) = (0, 0);
            }
            AllocationEvent::Allocated(told) => {
                sample_count += told.samples.len();
                call_count += told.stacks.iter().map(Vec::len).sum::<usize>();
                lost_count += told.lost_count;
            }
            AllocationEvent::MethodsTold(told) => method_count += told.methods.len(),
            AllocationEvent::MethodsComplete => writeln!(output, "all methods are told after {:.1?}", start.elapsed())?,
            AllocationEvent::MethodsEnded(error) => writeln!(output, "no more methods after {:.1?}: {error}", start.elapsed())?,
            AllocationEvent::Ended(error) => {
                writeln!(output, "ended after {:.1?}: {error}", start.elapsed())?;
                break;
            }
        }
    }
    writeln!(output, "{sample_count} samples with {call_count} calls, {method_count} methods, {lost_count} missing events")?;
    Ok(())
}
