//! Measures how long it takes to record a million samples of allocations and to answer the questions about them (MEMPROF-133), without any program. How to run
//! it is described in `perf/README.md`.

use std::{
    error::Error,
    io::{self, Write as _},
    time::{Duration, Instant},
};

use rustide_heap_snapshot::{AllocationFilter, AllocationGrouping, AllocationPart, AllocationRecord, AnalysisProgress, CompiledMethod, SampledAllocation};

/// How many samples there are.
const SAMPLE_COUNT: u64 = 1_000_000;
/// How many types they are of.
const TYPE_COUNT: u64 = 1_000;
/// How many methods there are.
const METHOD_COUNT: u64 = 5_000;
/// How many bytes the code of each method has.
const CODE_LENGTH: u32 = 0x100;
/// How many calls each sample has.
const DEPTH: u64 = 30;
/// How many methods each of them calls, at most.
const BRANCHES: u64 = 3;

/// Numbers that look random and are the same in each run.
struct Numbers(u64);

impl Numbers {
    /// Returns the next number.
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Returns the calls of a sample, the innermost first.
fn calls(numbers: &mut Numbers) -> Vec<u64> {
    let mut method = 0;
    let mut calls: Vec<u64> = (0..DEPTH)
        .map(|_| {
            // The first of them is called most of the time, so that there are some different ways but not a million.
            let choice = numbers.next() % 16;
            method = (method * BRANCHES + 1 + if choice < BRANCHES { choice } else { 0 }) % METHOD_COUNT;
            (method + 1) * u64::from(CODE_LENGTH)
        })
        .collect();
    calls.reverse();
    calls
}

/// Records the samples, asks all questions and prints how long each took.
fn main() -> Result<(), Box<dyn Error>> {
    let (mut record, mut numbers, progress) = (AllocationRecord::default(), Numbers(0x9E37_79B9_7F4A_7C15), AnalysisProgress::default());
    record.begin_recording();
    for key in 0..TYPE_COUNT {
        record.take_type(key, &format!("Shop.Type{key}"));
    }
    record.take_module(1, "Shop");
    for key in 0..METHOD_COUNT {
        let (type_name, namespace, name) = (format!("Shop.Part{}.Class{}", key % 20, key % 500), format!("Shop.Part{}", key % 20), format!("Method{key}"));
        let start = (key + 1) * u64::from(CODE_LENGTH);
        record.take_method(&CompiledMethod { key, module_key: 1, start, length: CODE_LENGTH, type_name: &type_name, namespace: &namespace, name: &name });
    }
    record.finish_methods();
    let mut recording = Duration::ZERO;
    for number in 0..SAMPLE_COUNT {
        let (calls, type_key) = (calls(&mut numbers), numbers.next() % TYPE_COUNT);
        let begin = Instant::now();
        record.take_sample(&SampledAllocation { time: Duration::from_micros(number * 60), type_key, thread_id: number % 8, calls: &calls, bytes: 100_000 });
        recording += begin.elapsed();
    }
    let mut output = io::stdout();
    writeln!(output, "{} samples of {DEPTH} calls, recorded in {recording:.1?}", record.sample_count())?;
    let begin = Instant::now();
    let selection = record.select(Duration::ZERO, Duration::MAX, &progress)?;
    writeln!(output, "putting them together: {:.1?}", begin.elapsed())?;
    let everything = AllocationFilter::default();
    let groupings = [AllocationGrouping::Type, AllocationGrouping::Method, AllocationGrouping::Part(AllocationPart::Namespace)];
    for grouping in groupings {
        let asked = Instant::now();
        let rows = selection.rows(grouping, &everything, &progress)?;
        writeln!(output, "{grouping:?}: {:.1?}, {} rows", asked.elapsed(), rows.len())?;
    }
    let calls_asked = Instant::now();
    let calls_tree = selection.calls(&everything, &progress)?;
    writeln!(output, "calls: {:.1?}, {} rows", calls_asked.elapsed(), calls_tree.rows().len())?;
    let callers_asked = Instant::now();
    let callers_tree = selection.callers(&everything, &progress)?;
    writeln!(output, "callers: {:.1?}, {} rows", callers_asked.elapsed(), callers_tree.rows().len())?;
    Ok(())
}
