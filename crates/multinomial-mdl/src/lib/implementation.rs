use std::collections::BTreeSet;
use std::fmt::{Debug, Formatter};

use anyhow::{Result, anyhow};
use log::{debug, error, info, trace};
use n0_error::e;
use prefix_free::{
    BitString, Construct, Describe, IntoDescribe, PrefixFreeError, U64Description, bit_vec_bits,
};
use rational::Rational;

use crate::implementation::Decision::{SPLIT, UNIFORM};
use crate::implementation::MultinomialModel::Split;
use crate::implementation::MultinomialModel::Uniform;
use crate::{MaximumLikelihood, MinimumDescriptionLength};

use super::Counts as CountsTrait;
use super::MultinomialModel as MultinomialModelTrait;

enum MultinomialModel<P: Probability> {
    Uniform {
        fraction: f64,
        dimension: usize,
    },
    Split {
        fraction: f64,
        p: P,
        split: BitString,
        probable: Box<MultinomialModel<P>>,
        improbable: Box<MultinomialModel<P>>,
    },
}

impl<P: Probability> MultinomialModel<P> {
    fn fraction(&self) -> f64 {
        match self {
            Uniform { fraction, .. } => *fraction,
            Split { fraction, .. } => *fraction,
        }
    }

    fn to_bits<'a>(&'a self) -> Box<dyn Iterator<Item = bool> + 'a> {
        match self {
            Uniform { dimension, .. } if *dimension < 2 => {
                let empty = vec![];
                Box::new(bit_vec_bits(&empty))
            }
            Uniform { .. } => {
                let single = vec![BitString::new(0, 1)];
                Box::new(bit_vec_bits(&single))
            }
            Split {
                split,
                p,
                probable,
                improbable,
                ..
            } => {
                let mut result: Vec<BitString> = vec![];
                result.push(BitString::new(1, 1));
                result.push(split.clone());

                let parent = bit_vec_bits(&result);
                Box::new(
                    parent
                        .chain(p.bits())
                        .chain(probable.bits())
                        .chain(improbable.bits()),
                )
            }
        }
    }
}

impl<P: Probability> Describe for MultinomialModel<P> {
    fn bits(&self) -> impl Iterator<Item = bool> {
        self.to_bits()
    }

    fn length(&self) -> u64 {
        match self {
            Uniform { dimension, .. } if *dimension < 2 => 0,
            Uniform { .. } => 1,
            Split {
                split,
                p,
                probable,
                improbable,
                ..
            } => 1 + split.length() + p.length() + probable.length() + improbable.length(),
        }
    }
}

impl<P: Probability + Construct> Construct for MultinomialModel<P> {
    type Context = ConstructMultinomialContext;

    fn construct_from_context<I: Iterator<Item = bool>>(
        context: &Self::Context,
        description: &mut I,
    ) -> Result<Self, PrefixFreeError> {
        let dimension = context.dimension;
        let fraction = context.fraction;
        debug!("Context: [{dimension}]: [{fraction:.3}]");
        let is_split = if dimension < 2 {
            false
        } else if let Some(bit) = description.next() {
            bit
        } else {
            return Err(e!(PrefixFreeError::InsufficientBits));
        };

        if is_split {
            let context = dimension as u8;
            let split_mask = BitString::construct_from_context(&context, description)?;
            debug!("Split mask: [{split_mask:?}]");
            let probable_count = split_mask.as_number().count_ones() - 1;
            let p = P::construct(description)?;
            let pf = p.p().decimal_value();
            let probable_context =
                ConstructMultinomialContext::new(probable_count as usize, fraction * pf);
            let probable = Box::new(Self::construct_from_context(
                &probable_context,
                description,
            )?);
            let improbable_context = ConstructMultinomialContext::new(
                dimension - probable_count as usize,
                fraction * (1.0 - pf),
            );
            let improbable = Box::new(Self::construct_from_context(
                &improbable_context,
                description,
            )?);
            Ok(MultinomialModel::Split {
                fraction,
                p,
                split: split_mask,
                probable,
                improbable,
            })
        } else {
            Ok(MultinomialModel::Uniform {
                fraction,
                dimension,
            })
        }
    }
}

#[derive(Default)]
struct ConstructMultinomialContext {
    dimension: usize,
    fraction: f64,
}

impl ConstructMultinomialContext {
    fn new(dimension: usize, fraction: f64) -> Self {
        ConstructMultinomialContext {
            dimension,
            fraction,
        }
    }
}

impl<P: Probability> MultinomialModelTrait for MultinomialModel<P> {
    fn len(&self) -> usize {
        match self {
            Uniform { dimension, .. } => *dimension as usize,
            Split { split, .. } => split.bit_count() as usize,
        }
    }

    fn probability(&self, i: usize) -> Result<Rational> {
        match self {
            Uniform { dimension, .. } => {
                if i != 0 && i <= *dimension {
                    Ok(Rational::new(1, *dimension as u64))
                } else {
                    Err(anyhow!("Invalid index in uniform: {i}"))
                }
            }
            Split {
                p,
                split,
                probable,
                improbable,
                ..
            } => {
                if self.len() <= 1 {
                    return Ok(Rational::one());
                }
                let is_probable = split.bit(i).ok_or(anyhow!("Index out of bounds"))?;
                let side = if is_probable { probable } else { improbable };
                let side_p = if side.len() > 1 {
                    let mut side_bits = *split;
                    if !is_probable {
                        side_bits.invert();
                    }
                    let mut it = side_bits.bits();
                    let mut k = 1;
                    for _ in 1..i {
                        if let Some(b) = it.next() {
                            if b {
                                k += 1;
                            }
                        } else {
                            return Err(anyhow!("Invalid index in split: {i}"));
                        }
                    }
                    side.probability(k)?
                } else {
                    Rational::one()
                };
                let pr = p.p();
                let n = pr.numerator();
                let w = pr.denominator();
                let nn = if is_probable { n } else { w };
                Ok(Rational::new(nn, n + w) * side_p)
            }
        }
    }

    fn evaluate<C: CountsTrait>(&self, counts: &C) -> Result<f64> {
        let model = self.length_of_model() as f64;
        let data = self.length_of_data_given_model(counts)?;
        Ok(model + data)
    }

    fn length_of_model(&self) -> u64 {
        match self {
            Uniform { dimension, .. } => {
                if *dimension == 0 {
                    return 0;
                } else {
                    return 1;
                }
            }
            Split {
                p,
                split,
                probable,
                improbable,
                ..
            } => {
                let probable_model_length = probable.length_of_model();
                let improbable_model_length = improbable.length_of_model();
                let model_length = 1
                    + p.length()
                    + split.length()
                    + probable_model_length
                    + improbable_model_length;
                model_length
            }
        }
    }

    fn length_of_data_given_model<C: CountsTrait>(&self, counts: &C) -> Result<f64> {
        let fraction = self.fraction();
        let mut result = 0.0;
        for (i, c) in (1..=counts.len()).zip(counts.iter()) {
            let pi = self.probability(i)?.decimal_value() * fraction;
            let item_length = -pi.log2();
            result += c as f64 * item_length;
        }
        Ok(result)
    }
}

impl<P: Probability> Debug for MultinomialModel<P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Uniform {
                dimension,
                fraction,
                ..
            } if *dimension < 2 => {
                f.write_str("uniform['' ")?;
                f.write_fmt(format_args!("d={dimension} f={fraction:.3}"))?;
                f.write_str("]")?;
            }
            Self::Uniform {
                dimension,
                fraction,
                ..
            } => {
                f.write_str("uniform['O' ")?;
                f.write_fmt(format_args!("d={dimension} f={fraction:.3}"))?;
                f.write_str("]")?;
            }
            Self::Split {
                p,
                split,
                probable,
                improbable,
                fraction,
                ..
            } => {
                f.write_str("split['I'")?;
                f.write_fmt(format_args!(" f={:.3}", fraction))?;
                f.write_fmt(format_args!(" s='{:?}'", split))?;
                f.write_fmt(format_args!(" p={:?}", p))?;
                f.write_fmt(format_args!(" prob{{{probable:?}}}"))?;
                f.write_fmt(format_args!(" imp{{{improbable:?}}}"))?;
                f.write_str("]")?;
            }
        }
        Ok(())
    }
}

trait Probability: Describe + Clone {
    fn p(&self) -> Rational;
}

/// p = n / (n + w) \in [0, 1]
#[derive(Clone)]
struct NaiveProbability {
    left: u64,
    right: u64,
    p: Rational,
    dl: U64Description,
    dr: U64Description,
}

impl NaiveProbability {
    fn new(left: u64, right: u64) -> NaiveProbability {
        let weight = left + right;
        let p = Rational::new(left, weight);
        let dl = left.into_describe();
        let dr = right.into_describe();
        NaiveProbability {
            left,
            right,
            p,
            dl,
            dr,
        }
    }
}

impl Probability for NaiveProbability {
    fn p(&self) -> Rational {
        self.p
    }
}

impl Describe for NaiveProbability {
    fn bits(&self) -> impl Iterator<Item = bool> {
        self.dl.bits().chain(self.dr.bits())
    }

    fn length(&self) -> u64 {
        self.dl.length() + self.dr.length()
    }
}

impl Construct for NaiveProbability {
    type Context = ();

    fn construct<I: Iterator<Item = bool>>(description: &mut I) -> Result<Self, PrefixFreeError> {
        let left = u64::construct(description)?;
        let right = u64::construct(description)?;
        Ok(NaiveProbability::new(left, right))
    }
}

impl Debug for NaiveProbability {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!(
            "[naive {:?} : {:?} ({}/{}) n={:?} m={:?}]",
            self.dl,
            self.dr,
            self.p.numerator(),
            self.p.denominator(),
            self.left,
            self.right,
        ))
    }
}

struct Counts {
    counts: Vec<u64>,
}

impl Counts {
    fn new(counts: Vec<u64>) -> Counts {
        Counts { counts }
    }
}

impl Debug for Counts {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("[#")?;
        for c in &self.counts {
            f.write_fmt(format_args!(" {c}"))?;
        }
        f.write_str(" #]")
    }
}

struct Pair {
    count: u64,
    index: usize,
}

impl Pair {
    fn new(count: u64, index: usize) -> Self {
        Pair { count, index }
    }
    fn count(&self) -> u64 {
        self.count
    }
}

impl Ord for Pair {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if self.count < other.count {
            trace!("Pair: {self:?} > {other:?}");
            std::cmp::Ordering::Greater
        } else if self.count == other.count {
            let result = self.index.cmp(&other.index);
            trace!("Pair: {self:?} {result:?} {other:?}");
            result
        } else {
            trace!("Pair: {self:?} < {other:?}");
            std::cmp::Ordering::Less
        }
    }
}

impl PartialOrd for Pair {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for Pair {}

impl PartialEq for Pair {
    fn eq(&self, other: &Self) -> bool {
        self.count == other.count && self.index == other.index
    }
}

impl Debug for Pair {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("<#{},@{}>", self.count, self.index))
    }
}

struct Sorted {
    mapping: BTreeSet<Pair>,
}

pub fn new_counts(counts: Vec<u64>) -> impl CountsTrait {
    Counts { counts }
}

impl Counts {
    fn encode_private<P: Probability, S: ModelingStrategy<P>>(
        &self,
        strategy: &S,
        fraction: f64,
    ) -> MultinomialModel<P> {
        trace!("Encode(*): [{self:?}]");
        if self.counts.is_empty() {
            return MultinomialModel::Uniform {
                fraction,
                dimension: 0,
            };
        }
        let mut sorted = Sorted {
            mapping: BTreeSet::new(),
        };
        for (count, i) in self.counts.iter().zip(1..) {
            sorted.mapping.insert(Pair::new(*count, i));
        }
        let placeholder = vec![Pair::new(0, 0)];
        let it = placeholder
            .iter()
            .chain(sorted.mapping.iter())
            .zip(sorted.mapping.iter())
            .skip(1);
        let mut max = 0;
        let mut threshold = 0;
        for pairs in it {
            let gap = pairs.0.count - pairs.1.count;
            if gap > max {
                max = gap;
                threshold = pairs.0.count();
            }
        }
        if max == 0 {
            return Uniform {
                fraction,
                dimension: self.counts.len(),
            };
        }
        let mut probable = vec![];
        let mut improbable = vec![];
        let mut probable_weight = 0;
        let mut improbable_weight = 0;
        let mut bits = 0u128;
        for count in &self.counts {
            bits = bits << 1;
            if *count >= threshold {
                probable.push(*count);
                probable_weight += *count;
                bits |= 1;
            } else {
                improbable.push(*count);
                improbable_weight += *count;
            }
        }
        let split = BitString::new(bits, self.counts.len() as u32);
        let early = strategy.decide_early(probable_weight, improbable_weight);
        let early_p = match &early {
            Some(UNIFORM) => {
                return MultinomialModel::Uniform {
                    fraction,
                    dimension: self.len(),
                };
            }
            Some(SPLIT(probability)) => Some(probability.clone()),
            None => None,
        };

        let (pn, pd) = if let Some(p) = &early_p {
            let r = p.p();
            (r.numerator() as u64, r.denominator() as u64)
        } else {
            (probable_weight, probable_weight + improbable_weight)
        };
        let pr = Rational::new(pn, pd).decimal_value();

        let probable_counts = Counts::new(probable);
        let improbable_counts = Counts::new(improbable);
        let probable_model = probable_counts.encode_private(strategy, fraction * pr);
        let improbable_model = improbable_counts.encode_private(strategy, fraction * (1.0 - pr));
        let final_p = if let Some(p) = early_p {
            p
        } else {
            match strategy
                .decide_late(
                    fraction,
                    &probable_model,
                    &probable_counts,
                    &improbable_model,
                    &improbable_counts,
                )
                .inspect_err(|e| error!("Error in decide_late: [{e:?}]"))
                .unwrap_or(UNIFORM)
            {
                UNIFORM => {
                    return MultinomialModel::Uniform {
                        fraction,
                        dimension: self.len(),
                    };
                }
                SPLIT(p) => p,
            }
        };
        MultinomialModel::<P>::Split {
            fraction,
            p: final_p,
            split,
            probable: Box::new(probable_model),
            improbable: Box::new(improbable_model),
        }
    }
}

impl CountsTrait for Counts {
    fn len(&self) -> usize {
        self.counts.len()
    }

    fn get(&self, i: usize) -> Result<u64> {
        self.counts.get(i).map(|c| *c).ok_or(anyhow!(""))
    }

    fn iter(&self) -> impl Iterator<Item = u64> {
        self.counts.iter().map(|c| *c)
    }

    fn as_maximum_likelihood(&self) -> Option<&impl MaximumLikelihood> {
        Some(self)
    }

    fn as_minimum_description_length(&self) -> Option<&impl MinimumDescriptionLength> {
        Some(self)
    }
}

impl MaximumLikelihood for Counts {
    fn maximum_likelihood_model(&self) -> impl MultinomialModelTrait {
        let result = self.encode_private(&MAXIMUM_LIKELIHOOD_STRATEGY, 1.0);
        info!("Encoded distribution {result:?} {{");
        let mut total = Rational::zero();
        for i in 1..=result.len() {
            match result.probability(i) {
                Ok(p) => {
                    total += p;
                    info!("  P[X={i}] = {} / {}", p.numerator(), p.denominator());
                }
                Err(e) => error!("Error: {i}: {e}"),
            }
        }
        info!(
            "}} (total: {} / {})",
            total.numerator(),
            total.denominator()
        );
        result
    }
}

impl MinimumDescriptionLength for Counts {
    fn minimum_description_length_model(&self) -> impl MultinomialModelTrait {
        let result = self.encode_private(&MINIMUM_DESCRIPTION_LENGTH_STRATEGY, 1.0);
        info!("Encoded distribution {result:?} {{");
        let mut total = Rational::zero();
        for i in 1..=result.len() {
            match result.probability(i) {
                Ok(p) => {
                    total += p;
                    info!("  P[X={i}] = {} / {}", p.numerator(), p.denominator());
                }
                Err(e) => error!("Error: {i}: {e}"),
            }
        }
        info!(
            "}} (total: {} / {})",
            total.numerator(),
            total.denominator()
        );
        result
    }
}

enum Decision<P: Probability> {
    UNIFORM,
    SPLIT(P),
}

trait ModelingStrategy<P: Probability> {
    fn decide_early(&self, _probable: u64, _improbable: u64) -> Option<Decision<P>> {
        None
    }
    fn decide_late<M: MultinomialModelTrait, C: CountsTrait>(
        &self,
        _fraction: f64,
        _probable: &M,
        _probable_counts: &C,
        _improbable: &M,
        _improbable_counts: &C,
    ) -> Result<Decision<P>> {
        Ok(UNIFORM)
    }
}

struct MaximumLikelihoodStrategy {}

const MAXIMUM_LIKELIHOOD_STRATEGY: MaximumLikelihoodStrategy = MaximumLikelihoodStrategy {};

impl ModelingStrategy<NaiveProbability> for MaximumLikelihoodStrategy {
    fn decide_early(&self, probable: u64, improbable: u64) -> Option<Decision<NaiveProbability>> {
        Some(SPLIT(NaiveProbability::new(probable, improbable)))
    }
}

struct MinimumDescriptionLengthStrategy {}

const MINIMUM_DESCRIPTION_LENGTH_STRATEGY: MinimumDescriptionLengthStrategy =
    MinimumDescriptionLengthStrategy {};

impl ModelingStrategy<NaiveProbability> for MinimumDescriptionLengthStrategy {
    fn decide_late<M: MultinomialModelTrait, C: CountsTrait>(
        &self,
        fraction: f64,
        probable: &M,
        probable_counts: &C,
        improbable: &M,
        improbable_counts: &C,
    ) -> Result<Decision<NaiveProbability>> {
        let mut probable_total = 0;
        let mut uniform_data = vec![];
        for c in probable_counts.iter() {
            probable_total += c;
            uniform_data.push(c);
        }
        let mut improbable_total = 0;
        for c in improbable_counts.iter() {
            improbable_total += c;
            uniform_data.push(c);
        }
        let p = NaiveProbability::new(probable_total, improbable_total);
        let probable_length = probable.evaluate(probable_counts)?;
        let improbable_length = improbable.evaluate(improbable_counts)?;
        let uniform_counts = Counts::new(uniform_data);
        let uniform_model = MultinomialModel::<NaiveProbability>::Uniform {
            fraction,
            dimension: uniform_counts.len(),
        };
        let uniform_length = uniform_model.evaluate(&uniform_counts)?;
        let split_length = (probable_counts.len() + improbable_counts.len()) as u64;
        if uniform_length
            < (1 + split_length + p.length()) as f64 + probable_length + improbable_length
        {
            Ok(UNIFORM)
        } else {
            Ok(SPLIT(p))
        }
    }
}

#[cfg(test)]
mod test {
    use log::debug;
    use n0_error::AnyError;
    use rand::RngExt;
    use test_log::test;

    use super::*;

    type NaiveMultinomialModel = MultinomialModel<NaiveProbability>;

    #[test]
    fn test_pair_ordering() {
        debug!("");
        let mut rng = rand::rng();
        let mut pairs = vec![];
        for i in 0..5 {
            for j in 0..5 {
                pairs.push(Pair::new(i, j));
            }
        }
        let mut sorted_set = BTreeSet::new();
        while !pairs.is_empty() {
            let i = rng.random_range(0..pairs.len());
            let pair = pairs.swap_remove(i);
            sorted_set.insert(pair);
        }
        let dummy = vec![Pair::new(0, 0)];
        let it = dummy
            .iter()
            .chain(sorted_set.iter())
            .zip(sorted_set.iter())
            .skip(1);
        for (first, second) in it {
            assert!(first.count >= second.count);
            if first.count == second.count {
                assert!(first.index <= second.index)
            }
            info!("Ordered: [{first:?}] before [{second:?}]");
        }
    }

    #[test]
    fn test_naive_probability() {
        debug!("");
        let p = NaiveProbability::new(173, 37);
        prefix_free_test::debug_matches_bits(&p);
    }

    #[test]
    fn test_maximum_likelihood_models() -> Result<(), AnyError> {
        test_maximum_likelihood(vec![100])?;
        test_maximum_likelihood(vec![100, 100])?;
        test_maximum_likelihood(vec![37, 100, 73, 100])?;
        Ok(())
    }

    fn test_maximum_likelihood(numbers: Vec<u64>) -> Result<(), AnyError> {
        debug!("");
        let dimension = numbers.len();
        let counts = new_counts(numbers);
        if let Some(ml) = counts.as_maximum_likelihood() {
            let model = ml.maximum_likelihood_model();
            info!("Original model: {model:?}");
            prefix_free_test::debug_matches_bits(&model);
            let context = ConstructMultinomialContext::new(dimension, 1.0);
            let reconstructed =
                NaiveMultinomialModel::construct_from_context(&context, &mut model.bits())?;
            assert!(model.bits().zip(reconstructed.bits()).all(|(m, r)| m == r));
            info!("Reconstructed:  {reconstructed:?}");
        }
        Ok(())
    }

    #[test]
    fn test_minimum_description_length() {
        debug!("");
        let counts = new_counts(vec![37, 100, 73]);
        if let Some(ml) = counts.as_minimum_description_length() {
            let model = ml.minimum_description_length_model();
            prefix_free_test::debug_matches_bits(&model);
        }
    }
}
