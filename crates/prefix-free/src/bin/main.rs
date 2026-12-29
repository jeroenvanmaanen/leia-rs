use std::{
    env,
    sync::Arc,
    time::{Duration, SystemTime},
};

use clap::Parser;
use log::{debug, info, warn};
use n0_error::AnyError;
use prefix_free::{Construct, Describe, U64Description, show_bits};
use primes::PrimeSet;
use rand::RngExt;

use crate::Command::{BENCHMARK, COMPUTE};

/// Compute prefix-free encodings of natural numbers
#[derive(Parser, Debug)]
enum Command {
    /// Compute the prefix-free encoding for the given natural number
    COMPUTE { numbers: Vec<u64> },
    BENCHMARK {
        /// Delay each thread with a random duration
        #[arg(short, long)]
        delay: bool,

        #[arg(short, long)]
        cycles: Option<usize>,

        thread_count: Option<usize>,
    },
}

fn main() {
    if let Err(error) = try_main() {
        eprintln!("{error:#?}");
    }
}

fn try_main() -> Result<(), AnyError> {
    env_logger::init();
    info!("Compute lattice");

    let command = Command::parse_from(env::args());
    info!("Command: [{command:?}]");

    match command {
        COMPUTE { numbers, .. } => compute(numbers)?,
        BENCHMARK {
            thread_count,
            cycles,
            delay,
            ..
        } => {
            let global_context = Arc::new(());
            let iterations = cycles.unwrap_or(10);
            let threads = thread_count.unwrap_or_else(num_cpus::get);
            info!("Benchmark: [{threads}] threads times [{iterations}] cycles");
            let start = SystemTime::now();
            let mut join_handles = vec![];
            for c in 1..=threads {
                let context = global_context.clone();
                let h = std::thread::spawn(move || {
                    run_thread(run_cycles, context, c, iterations, delay)
                });
                join_handles.push(h);
            }
            let mut duration_summed = Duration::from_secs(0);
            let mut duration_count = 0;
            for h in join_handles {
                match h.join() {
                    Ok(Ok(duration)) => {
                        duration_summed += duration;
                        duration_count += 1;
                    }
                    Ok(Err(e)) => {
                        warn!("Thread exited with error: [{e:?}]")
                    }
                    Err(e) => {
                        warn!("Error joining thread: [{e:?}]")
                    }
                }
            }
            info!("Stop benchmark");

            if duration_count > 0 {
                let duration_average = duration_summed / duration_count;
                info!("Average duration: [{duration_average:?}]");
            }
            if let Ok(duration) = SystemTime::now().duration_since(start) {
                info!("Elapsed time: [{duration:?}]");
            }
        }
    }

    Ok(())
}

fn compute(numbers: Vec<u64>) -> Result<(), AnyError> {
    for number in numbers {
        info!("");
        let d: U64Description = number.into();
        info!("Prefix-free description: [{d:?}]");
        debug!("Bits: [{}]", show_bits(&d));
        let n: u64 = Construct::construct(d.bits())?;
        info!("Reconstructed: [{n}]");
    }
    Ok(())
}

fn run_thread<C, F>(
    runner: F,
    estimator: Arc<C>,
    c: usize,
    cycles: usize,
    delay: bool,
) -> Result<Duration, AnyError>
where
    F: Fn(Arc<C>, u64, usize) -> Result<Duration, AnyError>,
{
    info!("Start thread: [{c}]");
    if delay {
        let millis = rand::rng().random_range(500..1000);
        info!("Wait for {millis}ms");
        std::thread::sleep(Duration::from_millis(millis));
        info!("Begin: [{c}]");
    }
    let p_c = primes::Sieve::new().iter().skip(c).next().unwrap();
    let duration_result = runner(estimator, p_c, cycles);
    if let Err(e) = &duration_result {
        warn!("Error in run_cycles: {e}");
    }
    info!("Stop thread: [{c}]");
    duration_result
}

fn run_cycles(_context: Arc<()>, _p_c: u64, _cycles: usize) -> Result<Duration, AnyError> {
    info!("Trivial runner");
    Ok(Duration::from_millis(1))
}
