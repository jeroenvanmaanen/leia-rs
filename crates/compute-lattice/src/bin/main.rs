use std::{
    env,
    sync::Arc,
    time::{Duration, SystemTime, SystemTimeError},
};

use clap::Parser;
use compute_lattice::{MdlProbability, ProbabilityEstimator, new_probability_estimator};
use log::{info, trace, warn};
use n0_error::{AnyError, e, stack_error};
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

fn main() -> Result<(), AnyError> {
    env_logger::init();
    info!("Compute lattice");

    let command = Command::parse_from(env::args());
    info!("Command: [{command:?}]");

    match command {
        COMPUTE {
            counts: count_values,
            ..
        } => compute(count_values)?,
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

fn compute(count_values: Vec<u64>) -> Result<(), AnyError> {
    if count_values.len() < 1 {
        info!("Empty distribution");
    } else if count_values.len() < 2 {
        info!("Singleton distribution: p = 1");
    } else {
        let n = count_values[0];
        let m = count_values[1];
        let probability_estimator = new_probability_estimator();
        let mdl_probability = probability_estimator.find(n, m)?;
        info!("Probability for [{n:?} : {m:?}] = [{mdl_probability:?}]");
        cheaper(&probability_estimator, &mdl_probability, n, m)?;
    }
    Ok(())
}

fn cheaper<E: ProbabilityEstimator, P: MdlProbability>(
    estimator: &E,
    mdl_probability: &P,
    n: u64,
    m: u64,
) -> Result<(), AnyError> {
    let _ = description_length(mdl_probability, n, m);
    if mdl_probability.is_cheapest() {
        return Ok(());
    }
    trace!("Not cheapest: [{:b}]", mdl_probability.index());
    let cheaper_mdl_probability = estimator.find_cheaper(mdl_probability)?;
    info!("Cheaper: [{cheaper_mdl_probability:?}]");
    cheaper(estimator, &cheaper_mdl_probability, n, m)?;
    Ok(())
}

fn description_length<MDL: MdlProbability>(mdl: &MDL, n: u64, m: u64) -> f64 {
    let parameter_length = mdl.description_length();
    let pr = mdl.probability();
    let p = pr.decimal_value();
    let per_left_bit = -(1.0 - p).log2();
    let per_right_bit = -p.log2();
    let result = parameter_length + (n as f64) * per_left_bit + (m as f64) * per_right_bit;
    info!(
        "Description length: [{pr:?}]: [{n}*{per_left_bit:.3}] : [{m}*{per_right_bit:.3}] -> [{result:.3}]"
    );
    result
}

fn run_thread(
    estimator: Arc<impl ProbabilityEstimator>,
    c: usize,
    cycles: usize,
    delay: bool,
) -> Result<Duration, AnyError> {
    info!("Start thread: [{c}]");
    if delay {
        let millis = rand::rng().random_range(500..1000);
        info!("Wait for {millis}ms");
        std::thread::sleep(Duration::from_millis(millis));
        info!("Begin: [{c}]");
    }
    let p_c = primes::Sieve::new().iter().skip(c).next().unwrap();
    let duration_result = run_cycles(estimator, p_c, cycles);
    if let Err(e) = &duration_result {
        warn!("Error in run_cycles: {e}");
    }
    info!("Stop thread: [{c}]");
    duration_result
}

fn run_cycles(
    estimator: Arc<impl ProbabilityEstimator>,
    p_c: u64,
    cycles: usize,
) -> Result<Duration, AnyError> {
    let p = 1.0 / (p_c as f64).sqrt();

    let mut n = 1;
    let mut m = 1;
    let mut f = Rational::new(n, n + m);

    let start = SystemTime::now();
    for i in 1..=cycles {
        let w = i as f64 * 100.0;
        n = (w * p) as u64;
        m = (w * (1.0 - p)) as u64;
        let estimate = estimator.find(n, m)?;
        f = estimate.probability();
    }
    let duration_result = SystemTime::now().duration_since(start);
    if let Ok(duration) = duration_result {
        info!("Elapsed time: [{duration:?}]");
        Some(duration)
    } else {
        None
    };

    let float_m_over_w = Rational::new(m, n + m).decimal_value();
    let float_f = f.decimal_value();
    let float_diff = (float_m_over_w - float_f).abs();
    info!("Estimate: 1/sqrt({p_c}) ~ [{p}] ~ [{n} : {m}] -> [{f}] ± [{float_diff}]");
    Ok(duration_result.map_err(|e| e!(OtherError::TimeError { source: e }))?)
}

#[stack_error(derive, add_meta, std_sources)]
pub enum OtherError {
    TimeError { source: SystemTimeError },
}
