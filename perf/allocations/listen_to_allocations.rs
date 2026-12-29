//! Listens to what a running .NET program allocates, as the Memory Profiler does, to measure what that costs the program (MEMPROF-132) and to compare what is
//! told with what the program really does. How to use it is described in `perf/README.md`.

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    io::{self, Write as _},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use rustide_process_diagnostics::{AllocationEvent, AllocationWatch, RuntimeTypeId, SessionClock, ToldAllocations, ToldMethods};

/// How many types and ways are printed.
const PRINTED_COUNT: usize = 6;
/// How many calls of a way are printed.
const PRINTED_CALLS: usize = 8;

/// What was told up to now.
#[derive(Debug, Default)]
struct Told {
    /// The names of the types.
    types: BTreeMap<RuntimeTypeId, String>,
    /// The samples and the bytes of each type.
    bytes_of_types: BTreeMap<RuntimeTypeId, (usize, u64)>,
    /// The samples and the bytes of each way to an allocation.
    bytes_of_ways: BTreeMap<Vec<u64>, (usize, u64)>,
    /// The ends and the names of the methods, by where their code begins.
    methods: BTreeMap<u64, (u64, String)>,
    /// How many samples there are.
    sample_count: usize,
    /// How many of them came without calls.
    without_calls: usize,
    /// How many events are missing.
    lost_count: u64,
}

impl Told {
    /// Takes in some allocations.
    fn take(&mut self, told: ToldAllocations) {
        self.types.extend(told.types.into_iter().map(|told_type| (told_type.id, told_type.name)));
        self.lost_count += told.lost_count;
        for sample in &told.samples {
            self.sample_count += 1;
            let of_type = self.bytes_of_types.entry(sample.type_id).or_default();
            *of_type = (of_type.0 + 1, of_type.1 + sample.bytes);
            if let Some(calls) = sample.stack.and_then(|stack| told.stacks.get(stack)) {
                let of_way = self.bytes_of_ways.entry(calls.clone()).or_default();
                *of_way = (of_way.0 + 1, of_way.1 + sample.bytes);
            } else {
                self.without_calls += 1;
            }
        }
    }

    /// Takes in the names of some methods.
    fn name(&mut self, told: ToldMethods) {
        self.methods.extend(told.methods.into_iter().map(|method| {
            let end = method.start.saturating_add(u64::from(method.length));
            (method.start, (end, format!("{}.{}", method.type_name, method.name)))
        }));
    }

    /// Returns the name of the method that the call `address` is in.
    fn method(&self, address: u64) -> Option<&str> {
        let (_, (end, name)) = self.methods.range(..=address).next_back()?;
        (address < *end).then_some(name)
    }

    /// Writes the largest types and ways to `output`.
    fn print(&self, output: &mut impl io::Write) -> io::Result<()> {
        writeln!(output, "{} samples, {} without calls, {} missing events", self.sample_count, self.without_calls, self.lost_count)?;
        let mut types: Vec<_> = self.bytes_of_types.iter().collect();
        types.sort_unstable_by_key(|(_, (_, bytes))| std::cmp::Reverse(*bytes));
        for (type_id, (samples, bytes)) in types.into_iter().take(PRINTED_COUNT) {
            writeln!(output, "type {}: {samples} samples, {} MB", self.types.get(type_id).map_or("?", String::as_str), bytes / 1_000_000)?;
        }
        let calls = || self.bytes_of_ways.iter().flat_map(|(calls, (samples, _))| calls.iter().map(move |call| (*call, *samples)));
        let (all, unknown) =
            calls().fold((0, 0), |(all, unknown), (call, samples)| (all + samples, unknown + if self.method(call).is_none() { samples } else { 0 }));
        writeln!(output, "{} different ways; {} methods; {unknown} of {all} calls have no name", self.bytes_of_ways.len(), self.methods.len())?;
        let mut ways: Vec<_> = self.bytes_of_ways.iter().collect();
        ways.sort_unstable_by_key(|(_, (_, bytes))| std::cmp::Reverse(*bytes));
        for (calls, (samples, bytes)) in ways.into_iter().take(PRINTED_COUNT) {
            let names: Vec<&str> = calls.iter().take(PRINTED_CALLS).map(|call| self.method(*call).unwrap_or("?")).collect();
            writeln!(output, "way: {samples} samples, {} MB: {}", bytes / 1_000_000, names.join(" < "))?;
        }
        Ok(())
    }
}

/// Listens to the process whose number is the first argument for as many seconds as the second one says, and prints what was told.
fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let process_id = arguments.next().ok_or("the number of the process is missing")?.parse()?;
    let limit = Duration::from_secs(arguments.next().ok_or("the number of seconds is missing")?.parse()?);
    let (sender, receiver) = mpsc::channel();
    let has_unknown_methods = Arc::new(AtomicBool::new(false));
    let has_unknown = Arc::clone(&has_unknown_methods);
    let _watch = AllocationWatch::start(process_id, &SessionClock::start(), move |event| {
        // Nobody listens any more once this has printed its last line.
        drop(sender.send(event));
        has_unknown.load(Ordering::Relaxed)
    });
    let (mut output, start, mut told) = (io::stdout(), Instant::now(), Told::default());
    while let Ok(event) = receiver.recv_timeout(limit.saturating_sub(start.elapsed())) {
        match event {
            AllocationEvent::Listening => writeln!(output, "listening after {:.1?}", start.elapsed())?,
            AllocationEvent::ChosenAtRandom => {
                writeln!(output, "the runtime chooses its samples at random, known after {:.1?}", start.elapsed())?;
                told = Told { methods: told.methods, ..Told::default() };
            }
            AllocationEvent::Allocated(allocations) => {
                if allocations.stacks.iter().flatten().any(|call| told.method(*call).is_none()) {
                    has_unknown_methods.store(true, Ordering::Relaxed);
                }
                told.take(allocations);
            }
            AllocationEvent::MethodsTold(methods) => told.name(methods),
            AllocationEvent::MethodsComplete => {
                has_unknown_methods.store(false, Ordering::Relaxed);
                writeln!(output, "all methods are told after {:.1?}", start.elapsed())?;
            }
            AllocationEvent::MethodsEnded(error) => writeln!(output, "no more methods after {:.1?}: {error}", start.elapsed())?,
            AllocationEvent::Ended(error) => {
                writeln!(output, "ended after {:.1?}: {error}", start.elapsed())?;
                break;
            }
        }
    }
    told.print(&mut output)?;
    Ok(())
}
