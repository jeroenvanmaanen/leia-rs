use std::env;

use anyhow::Result;
use clap::Parser;
use compute_lattice::{ProbabilityEstimator, new_probability_estimator};
use log::info;

use crate::Command::COMPUTE;

/// Compute a lattice of probabilities for a multinomial distribution
#[derive(Parser, Debug)]
enum Command {
    /// Compute the probabilities for the given distribution
    COMPUTE { counts: Vec<u64> },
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
                let mut probability_estimator = new_probability_estimator();
                let mdl_probability = probability_estimator.find(n, m);
                info!("Probability for [{n:?} : {m:?}] = [{mdl_probability:?}]")
            }
        }
    }

    Ok(())
}
