use std::{
    env,
    sync::Arc,
    time::{Duration, SystemTime},
};

use anyhow::Result;
use clap::Parser;
use compute_lattice::{MdlProbability, ProbabilityEstimator, new_probability_estimator};
use log::{info, warn};
use primes::PrimeSet;
use rand::RngExt;
use rational::Rational;

use crate::Command::{BENCHMARK, COMPUTE};

/// Compute a lattice of probabilities for a multinomial distribution
#[derive(Parser, Debug)]
enum Command {
    /// Compute the probabilities for the given distribution
    COMPUTE { counts: Vec<u64> },
    BENCHMARK {
        /// Delay each thread with a random duration
        #[arg(short, long)]
        delay: bool,

        #[arg(short, long)]
        cycles: Option<usize>,

        thread_count: Option<usize>,
    },
}

fn main() -> Result<()> {
    env_logger::init();
    info!("Compute lattice");

    let command = Command::parse_from(env::args());
    info!("Command: [{command:?}]");

    match command {
        COMPUTE {
            counts: count_values,
            ..
        } => {
            if count_values.len() < 1 {
                info!("Empty distribution");
            } else if count_values.len() < 2 {
                info!("Singleton distribution: p = 1");
            } else {
                let n = count_values[0];
                let m = count_values[1];
                let probability_estimator = new_probability_estimator();
                let mdl_probability = probability_estimator.find(n, m);
                info!("Probability for [{n:?} : {m:?}] = [{mdl_probability:?}]")
            }
        }
        BENCHMARK {
            thread_count,
            cycles,
            delay,
            ..
        } => {
            let probability_estimator = Arc::new(new_probability_estimator());
            let iterations = cycles.unwrap_or(10);
            let threads = thread_count.unwrap_or_else(num_cpus::get);
            info!("Benchmark: [{threads}] threads times [{iterations}] cycles");
            let start = SystemTime::now();
            let mut join_handles = vec![];
            for c in 1..=threads {
                let estimator = probability_estimator.clone();
                let h = std::thread::spawn(move || run_thread(estimator, c, iterations, delay));
                join_handles.push(h);
            }
            for h in join_handles {
                if let Err(e) = h.join() {
                    warn!("Error joining thread: [{e:?}]")
                }
            }
            info!("Stop benchmark");
            if let Ok(duration) = SystemTime::now().duration_since(start) {
                info!("Elapsed time: [{duration:?}]");
            }
        }
    }

    Ok(())
}

fn run_thread(estimator: Arc<impl ProbabilityEstimator>, c: usize, cycles: usize, delay: bool) {
    info!("Start thread: [{c}]");
    if delay {
        let millis = rand::rng().random_range(500..1000);
        info!("Wait for {millis}ms");
        std::thread::sleep(Duration::from_millis(millis));
        info!("Begin: [{c}]");
    }
    let start = SystemTime::now();
    let p_c = primes::Sieve::new().iter().skip(c).next().unwrap();
    let p = 1.0 / (p_c as f64).sqrt();
    let mut n = 1;
    let mut m = 1;
    let mut f = Rational::new(1, 2);
    for i in 1..=cycles {
        let w = i as f64 * 100.0;
        n = (w * p) as u64;
        m = (w * (1.0 - p)) as u64;
        let estimate = estimator.find(n, m);
        f = estimate.probability();
    }
    if let Ok(duration) = SystemTime::now().duration_since(start) {
        info!("Elapsed time: [{duration:?}]");
    }
    let float_m_over_w = Rational::new(m, n + m).decimal_value();
    let float_f = f.decimal_value();
    let float_diff = (float_m_over_w - float_f).abs();
    info!("Estimate: sqrt({p_c}) ~ [{p}] ~ [{n} : {m}] -> [{f}] ± [{float_diff}]");
    info!("Stop thread: [{c}]");
}
