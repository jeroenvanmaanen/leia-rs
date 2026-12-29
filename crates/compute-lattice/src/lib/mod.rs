use std::{
    f64::{self, consts::PI},
    fmt::Debug,
};

use chashmap::CHashMap;
use log::{debug, error, trace, warn};
use n0_error::{e, stack_error};
use prefix_free::{Describe, U64Description};
use rational::Rational;

use crate::Edges::{IncludeBoth, IncludeHigh, IncludeLow, IncludeNone};

pub trait MdlProbability: Debug {
    fn probability(&self) -> Rational;
    fn description_length(&self) -> f64;
    fn index(&self) -> u64;
    fn is_cheapest(&self) -> bool {
        self.index() <= 1
    }
}

#[derive(Clone, Copy, Debug)]
struct MdlProbabilityValue {
    probability: Rational,
    floor: u64,
    index: u64,
    description_length: f64,
    mapped: u64,
}

impl MdlProbabilityValue {
    fn new(probability: Rational, floor: u64, index: u64, mapped: u64) -> Self {
        let description_length = if index == 0 {
            1.0
        } else {
            let description: U64Description = (index - 1).into();
            (description.length() + 1) as f64
        };
        MdlProbabilityValue {
            probability,
            floor,
            index,
            description_length,
            mapped,
        }
    }
    fn flipped(&self) -> MdlProbabilityValue {
        MdlProbabilityValue {
            probability: Rational::one() - self.probability,
            floor: self.floor,
            index: self.index,
            description_length: self.description_length,
            mapped: self.mapped,
        }
    }
}

impl MdlProbability for MdlProbabilityValue {
    fn probability(&self) -> Rational {
        self.probability
    }
    fn description_length(&self) -> f64 {
        self.description_length
    }
    fn index(&self) -> u64 {
        self.index
    }
}

pub trait ProbabilityEstimator: Send + Sync {
    fn find(&self, n: u64, m: u64) -> Result<impl MdlProbability, EstimationError>;
    fn find_cheaper<P: MdlProbability>(&self, p: &P) -> Result<impl MdlProbability, CheaperError>;
}

pub fn new_probability_estimator() -> impl ProbabilityEstimator {
    SparseProbabilityTree::new()
}

struct SparseProbabilityTree {
    nodes: CHashMap<u64, u64>,
    values: CHashMap<u64, MdlProbabilityValue>,
}

impl SparseProbabilityTree {
    fn new() -> Self {
        let nodes = CHashMap::new();
        let values = CHashMap::new();

        let mdl_zero = mdl_zero();
        let mdl_half = mdl_half();
        let mapped_zero = map_probability(mdl_zero.probability);
        let mapped_half = map_probability(mdl_half.probability);
        values.insert(mapped_zero, mdl_zero);
        values.insert(mapped_half, mdl_half);
        nodes.insert(1, mapped_half);
        let mut left = 1;
        let mut right = 1;
        while left <= u64::MAX >> 1 {
            left = left << 1;
            right = (right << 1) | 1;
            trace!("Mapped half: [{right:>64b}]");
            nodes.insert(right, mapped_half);
        }

        SparseProbabilityTree { nodes, values }
    }
}

#[derive(Clone, Copy)]
struct Level {
    mask: u64,
    tail_mask: u64,
    head_mask: u64,
    tail_length: u64,
    floor: u64,
}

impl Level {
    fn new() -> Self {
        let mask = SCALE_INT;
        let tail_mask = (mask << 1) - 1;
        Level {
            mask,
            tail_mask,
            head_mask: !tail_mask,
            tail_length: f64::MANTISSA_DIGITS as u64,
            floor: 0,
        }
    }

    fn descend(&mut self) -> Result<(), PrecisionErrorCause> {
        if self.tail_length == 0 {
            return Err(e!(PrecisionErrorCause::DescendError));
        }
        self.mask >>= 1;
        self.tail_mask >>= 1;
        self.head_mask = !self.tail_mask;
        self.tail_length -= 1;
        self.floor += 1;
        return Ok(());
    }
}

fn mdl_half() -> MdlProbabilityValue {
    let f = Rational::new(1, 2);
    let m = map_probability(f);
    MdlProbabilityValue::new(f, 0, 0, m)
}

fn mdl_zero() -> MdlProbabilityValue {
    let f = Rational::zero();
    let m = map_probability(f);
    MdlProbabilityValue::new(f, 1, 0, m)
}

impl ProbabilityEstimator for SparseProbabilityTree {
    fn find(&self, n: u64, m: u64) -> Result<impl MdlProbability, EstimationError> {
        if n == m {
            return Ok(mdl_half());
        }
        let w = n + m;
        if n < m {
            self.find_non_trivial(n, w).map(|v| v.flipped())
        } else {
            self.find_non_trivial(m, w)
        }
    }

    fn find_cheaper<P: MdlProbability>(&self, p: &P) -> Result<impl MdlProbability, CheaperError> {
        let index = p.index();
        if index < 1 {
            return Err(e!(CheaperError::AtCheapestError));
        }
        let mut cursor = index;
        while cursor > 1 {
            cursor >>= 1;
            trace!("Find cheaper: [{index:b}]: [{cursor:b}]");
            let mapped = *self
                .nodes
                .get(&cursor)
                .ok_or(e!(CheaperError::NotFoundError))?;
            let cheaper = *self
                .values
                .get(&mapped)
                .ok_or(e!(CheaperError::NotFoundError))?;
            if cheaper.index == index {
                continue;
            }
            let probability = p.probability();
            if probability > Rational::one() - probability {
                return Ok(cheaper.flipped());
            } else {
                return Ok(cheaper);
            }
        }
        Err(e!(CheaperError::AtCheapestError))
    }
}

impl SparseProbabilityTree {
    fn find_non_trivial(&self, n: u64, w: u64) -> Result<MdlProbabilityValue, EstimationError> {
        debug!("Find non-trivial: [{n}/{w}]");
        if n == 0 {
            return Ok(mdl_zero());
        }
        let probability = Rational::new(n, w);
        let mapped = map_probability(probability);
        trace!("Mapped prob.: [{mapped:>64b}]");
        let confidence = if w > 0 {
            let margin = w.isqrt();
            w - margin
        } else {
            w
        };
        let floor = confidence
            .checked_ilog2()
            .and_then(|i| i.checked_sub(1))
            .unwrap_or(0) as u64;
        debug!("Floor: [{floor}]");
        self.find_closest(mapped, floor, probability)
    }

    fn find_closest(
        &self,
        mapped: u64,
        floor: u64,
        probability: Rational,
    ) -> Result<MdlProbabilityValue, EstimationError> {
        let mut level = Level::new();
        level.descend().map_err(|e| {
            e!(EstimationError::PrecisionError {
                best_estimation: Box::new(mdl_half()),
                source: e,
            })
        })?;
        let candidate = self.find_mapped(1, &mut level, mapped, floor)?;
        let candidate_mapped = candidate.mapped;
        if candidate_mapped == mapped {
            debug!(
                "Exact match:  [{mapped:>64b}] [{probability}] [{candidate_mapped:>64b}] [{}]",
                candidate.probability
            );
            return Ok(candidate);
        } else {
            let offset = 1 << (f64::MANTISSA_DIGITS - floor as u32);
            let mut level = Level::new();
            level.descend().map_err(|e| {
                e!(EstimationError::PrecisionError {
                    best_estimation: Box::new(mdl_half()),
                    source: e,
                })
            })?;
            let other_mapped = if candidate_mapped < mapped {
                debug!("Smaller match: [{candidate_mapped:>64b}]: [{mapped:>64b}]");
                let other_mapped = mapped + offset;
                Some(other_mapped).filter(|om| *om < map_probability(Rational::new(1, 2)))
            } else {
                debug!("Larger match: [{candidate_mapped:>64b}]: [{mapped:>64b}]");
                let other_mapped = mapped - offset;
                Some(other_mapped).filter(|om| *om > map_probability(Rational::zero()))
            };
            if let Some(other_mapped) = other_mapped {
                let other_candidate = self.find_mapped(1, &mut level, other_mapped, floor)?;
                let other_candidate_mapped = other_candidate.mapped;
                debug!("Other cand.:  [{other_candidate_mapped:>64b}]");
                let difference = candidate_mapped ^ other_candidate_mapped;
                debug!("Difference:   [{difference:>64b}]",);
                if (other_mapped > mapped
                    && other_candidate_mapped > mapped
                    && other_candidate_mapped - mapped < mapped - candidate_mapped)
                    || (other_mapped < mapped
                        && other_candidate_mapped < mapped
                        && mapped - other_candidate_mapped < candidate_mapped - mapped)
                {
                    debug!("[{candidate:?}] # [{probability:?}] ~ [{other_candidate:?}]");
                    return Ok(other_candidate);
                }
            }
        }
        Ok(candidate)
    }

    fn find_mapped(
        &self,
        mut root: u64,
        level: &mut Level,
        mapped: u64,
        floor: u64,
    ) -> Result<MdlProbabilityValue, EstimationError> {
        let mut previous = mdl_half();
        loop {
            let mask = level.mask;
            if mask < 4 {
                let previous_floor = previous.floor;
                warn!(
                    "Exceeded precision; mask: [{mask}] [{previous_floor}] [{root:b}] [{mapped:b}] [{floor}]"
                );
                return Err(e!(EstimationError::PrecisionErrorReason {
                    best_estimation: Box::new(previous),
                    kind: PrecisionErrorKind::MaskUnderflow,
                }));
            }
            let next_bit = (root == 0 || (mapped & mask) != 0) as u64;
            debug!("Find mapped:  [{root:b}] [{floor}] [{next_bit}]");
            trace!("Mask:         [{mask:>64b}]");
            trace!("Mapped:       [{mapped:>64b}]");
            let mapped_root = if let Some(mapped) = self.nodes.get(&root).map(|v| *v) {
                mapped
            } else {
                let this_bit = root & 1;
                let parent = root >> 1;
                let child = root << 1 | next_bit;
                trace!("Lookup parent: [{parent:b}]");
                let mapped_parent_option = self.nodes.get(&parent).map(|v| *v);
                let parent_bit = if let Some(mapped_parent) = mapped_parent_option {
                    trace!("Mapped parent [{mapped_parent:>64b}]");
                    let b = (mapped_parent & (mask << 1) != 0) as u64;
                    if let Some(parent_value) = self.values.get(&mapped_parent) {
                        trace!("Value for mapped key [{}]", parent_value.probability);
                        if b == this_bit {
                            self.nodes.insert(child, mapped_parent);
                        }
                        b
                    } else {
                        error!("Missing value for mapped key [{mapped_parent:>64b}]");
                        panic!("Missing value for mapped key [{mapped_parent:>64b}]");
                    }
                } else {
                    2
                };
                trace!("Parent bit: [{parent_bit}]: next bit: [{next_bit}]");
                if let Some(m) = mapped_parent_option
                    && parent_bit == this_bit
                {
                    m
                } else {
                    let head_mask = level.head_mask;
                    let head_mapped = mapped & head_mask;
                    let left_mapped = head_mapped;
                    let right_mapped = left_mapped | mask;
                    trace!("Head mask:    [{head_mask:>64b}]");
                    trace!("Head mapped:  [{head_mapped:>64b}]");
                    trace!("Left mapped:  [{left_mapped:>64b}]");
                    trace!("Right mapped: [{right_mapped:>64b}]");
                    if left_mapped == right_mapped {
                        warn!("Left mapped is the same as right mapped");
                        return Err(e!(EstimationError::PrecisionErrorReason {
                            best_estimation: Box::new(previous),
                            kind: PrecisionErrorKind::MappedCollision,
                        }));
                    }
                    let left_probability = unmap_probability(left_mapped);
                    let right_probability = unmap_probability(right_mapped);
                    if left_probability == right_probability {
                        warn!(
                            "Left probability is the same as right probability: [{left_mapped:>64b}] [{right_mapped:>64b}]"
                        );
                        return Err(e!(EstimationError::PrecisionErrorReason {
                            best_estimation: Box::new(previous),
                            kind: PrecisionErrorKind::ProbabilityCollision,
                        }));
                    }
                    let probability =
                        find_fraction(left_probability, right_probability, IncludeHigh);
                    let level_floor = level.floor;
                    trace!("Probability:  [{probability}] [{level_floor}]");
                    let value_mapped = map_probability(probability);
                    let value =
                        MdlProbabilityValue::new(probability, level_floor, child, value_mapped);
                    trace!("Value mapped: [{value_mapped:>64b}]");
                    self.values.insert(value_mapped, value);
                    let mut tail_length = level.tail_length + 1;
                    loop {
                        let cursor = value_mapped >> tail_length;
                        trace!(
                            "Insert value mapped into   [{:b}]: [{}]",
                            cursor, tail_length
                        );
                        self.nodes.insert(cursor, value_mapped);
                        trace!("Inserted value mapped into [{:b}]", cursor);
                        if tail_length < 1 {
                            break;
                        }
                        tail_length -= 1;
                    }
                    trace!(
                        "Stored [{child:b}] -> [{value_mapped:>64b}] = [{}] ({})",
                        &value.probability, &value.floor
                    );
                    value_mapped
                }
            };
            let value = *self.values.get(&mapped_root).unwrap();
            trace!(
                "Probability*: [{}] [{}] [{:>64b}]",
                &value.probability, &value.floor, &value.mapped
            );
            if level.floor > floor {
                return Ok(previous);
            } else if value.floor == floor {
                return Ok(value);
            } else if let Err(e) = level.descend() {
                return Err(e!(EstimationError::PrecisionError {
                    best_estimation: Box::new(value),
                    source: e,
                }));
            } else {
                previous = value;
                root = (root << 1) | next_bit;
            }
        }
    }
}

const SCALE_INT: u64 = 1u64 << f64::MANTISSA_DIGITS;
const SCALE_FLOAT: f64 = SCALE_INT as f64;

fn map_probability(probability: Rational) -> u64 {
    debug_assert!(
        probability >= Rational::zero(),
        "{probability} is not at least zero"
    );
    debug_assert!(
        probability <= Rational::new(1, 2),
        "{probability} is not at most one half"
    );
    let p = probability.decimal_value();
    let mapped_cosine = 1.0 - 2.0 * p;
    trace!(
        "Mapped cosine: [{mapped_cosine:.5}]: [{:.5}]",
        mapped_cosine.acos()
    );
    let mapped_float = 1.0 + (2.0 * mapped_cosine.acos() / PI); // ∈ [1, 2]
    trace!("Mapped float:  [{mapped_float:.5}]");
    let result = (mapped_float * SCALE_FLOAT).floor() as u64;
    if result >= 2 * SCALE_INT {
        2 * SCALE_INT - 1
    } else {
        result
    }
}

fn unmap_probability(mapped_int: u64) -> f64 {
    let angle = (mapped_int as f64 / SCALE_FLOAT - 1.0) * PI / 2.0; // ∈ [0, π)
    trace!("Unmapped angle: [{angle:.5}]");
    debug_assert!(angle >= 0.0, "{angle} is not at least zero");
    debug_assert!(angle <= PI / 2.0, "{angle} is not at most π/2");
    (1.0 - angle.cos()) / 2.0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Edges {
    IncludeNone,
    IncludeLow,
    IncludeHigh,
    IncludeBoth,
}

fn swap(edges: Edges) -> Edges {
    match edges {
        Edges::IncludeNone => Edges::IncludeNone,
        Edges::IncludeLow => Edges::IncludeHigh,
        Edges::IncludeHigh => Edges::IncludeLow,
        Edges::IncludeBoth => Edges::IncludeBoth,
    }
}

fn find_fraction(low: f64, high: f64, edges: Edges) -> Rational {
    let fraction = if low <= high {
        find_fraction_recursive(low, high, edges)
    } else {
        find_fraction_recursive(high, low, swap(edges))
    };
    debug!("{low} ≤ {fraction} ≤ {high} ({edges:?})");
    fraction
}

fn find_fraction_recursive(low: f64, high: f64, edges: Edges) -> Rational {
    if low >= high {
        panic!("{low} ≥ {high}")
    }
    let low_ceiling = low.ceil();
    if does_fit(low, low_ceiling, high, edges) {
        let result = Rational::new(low.ceil() as u64, 1);
        trace!("{low} ≤ {result} ≤ {high} ({edges:?})");
        return result;
    }
    let integer = low.floor();
    let mut new_low = low - integer;
    let new_high = high - integer;
    if new_low <= 0.0 {
        new_low = 1.0 / (1.0 / new_high + 2.0);
    }
    let fraction = find_fraction_recursive(1.0 / new_high, 1.0 / new_low, swap(edges)).inverse();
    trace!("{low} ≤ {integer} + {fraction} ≤ {high} ({edges:?})");
    Rational::new(integer as u64, 1) + fraction
}

fn does_fit(low: f64, mid: f64, high: f64, edges: Edges) -> bool {
    if mid < low || mid > high {
        return false;
    }
    if edges == IncludeBoth {
        return true;
    }
    if (edges == IncludeNone || edges == IncludeLow) && mid >= high {
        return false;
    } else if (edges == IncludeNone || edges == IncludeHigh) && mid <= low {
        return false;
    }
    return true;
}

#[stack_error(derive, add_meta, std_sources)]
pub enum EstimationError {
    PrecisionErrorReason {
        best_estimation: Box<dyn MdlProbability + Send + Sync>,
        kind: PrecisionErrorKind,
    },
    PrecisionError {
        best_estimation: Box<dyn MdlProbability + Send + Sync>,
        source: PrecisionErrorCause,
    },
}

#[derive(Debug)]
pub enum PrecisionErrorKind {
    MaskUnderflow,
    MappedCollision,
    ProbabilityCollision,
}

#[stack_error(derive, add_meta)]
pub enum PrecisionErrorCause {
    DescendError,
}

#[stack_error(derive, add_meta, std_sources)]
pub enum CheaperError {
    AtCheapestError,
    NotFoundError,
}

#[cfg(test)]
mod test {
    use super::*;
    use log::info;
    use test_log::test;

    #[test]
    fn test_full_level() -> Result<(), EstimationError> {
        let mut level = Level::new();
        for _ in 0..5 {
            level.descend().unwrap();
        }
        let head_length = f64::MANTISSA_DIGITS as u64 - level.tail_length;
        let start = 1 << head_length;
        let end = 2 * start;
        let probability_tree = SparseProbabilityTree::new();
        let mut previous_p = Rational::zero();
        for root in start..end {
            let mut level_cursor = level.clone();
            debug!("Root: {root:b}");
            trace!("Mapped root:  [{:b}]", root << level.tail_length);
            let p = probability_tree
                .find_mapped(
                    root,
                    &mut level_cursor,
                    root << level.tail_length,
                    head_length,
                )?
                .probability;
            let mapped = map_probability(p);
            let unmapped = unmap_probability(mapped);
            trace!(
                "Mapped guess: [{mapped:b}]: [{p:?}]: [{unmapped:.5}]: [{:.5}]",
                p.decimal_value() - unmapped
            );
            let distance = (p - previous_p).decimal_value();
            let d = p.decimal_value();
            info!("Full level probability: [{p:?}] ~ [{d:.5}]: [{distance:.5}]");
            previous_p = p;
        }
        Ok(())
    }

    fn test_continued_fraction(
        a: Rational,
        b: Rational,
        include_a: bool,
        include_b: bool,
        expected: Rational,
    ) {
        let continued_fraction = continued_fraction_expand_r(a, b, include_a, include_b);
        let rational = continued_fraction_compute(&mut continued_fraction.iter());
        info!("");
        info!("Interval: {include_a}, {a}, {b}, {include_b}");
        info!("Continued fraction expand: {continued_fraction:?}");
        info!("Corresponding rational: {rational}");
        if include_a {
            assert!(a <= rational);
        } else {
            assert!(a < rational);
        }
        if include_b {
            assert!(rational <= b);
        } else {
            assert!(rational < b);
        }
        assert_eq!(expected, rational);
    }

    #[test]
    fn test_continued_fractions() {
        info!("");
        info!("Test continued fractions");
        test_continued_fraction(
            Rational::new(5, 4),
            Rational::new(1330, 1000),
            false,
            false,
            Rational::new(9, 7),
        );
        test_continued_fraction(
            Rational::new(5, 4),
            Rational::new(1330, 1000),
            true,
            false,
            Rational::new(5, 4),
        );
        test_continued_fraction(
            Rational::new(124, 100),
            Rational::new(5, 4),
            false,
            false,
            Rational::new(36, 29),
        );
        test_continued_fraction(
            Rational::new(1241, 1000),
            Rational::new(5, 4),
            false,
            true,
            Rational::new(5, 4),
        );
    }

    #[test]
    fn test_fractions() {
        found_fraction_is_within_bounds(3.5, 4.5);
        found_fraction_is_within_bounds(0.0, 1.0);
        found_fraction_is_within_bounds(0.125, 0.1251);
        found_fraction_is_within_bounds(0.124999, 0.125);
        found_fraction_is_within_bounds(0.99998, 0.99999);
        found_fraction_is_within_bounds(0.3181818, 0.3181819);
        found_fraction_is_within_bounds(0.6249999, 0.6250001);
        found_fraction_is_within_bounds(0.6249999, 0.6250001);
    }

    fn found_fraction_is_within_bounds(low: f64, high: f64) {
        let r = find_fraction(low, high, IncludeBoth).decimal_value();
        assert!(low <= r && r <= high, "Expected {low} ≤ {r} ≤ {high}");
        let r = find_fraction(low, high, IncludeLow).decimal_value();
        assert!(low <= r && r < high, "Expected {low} ≤ {r} < {high}");
        let r = find_fraction(low, high, IncludeHigh).decimal_value();
        assert!(low < r && r <= high, "Expected {low} < {r} ≤ {high}");
        let r = find_fraction(low, high, IncludeNone).decimal_value();
        assert!(low < r && r < high, "Expected {low} < {r} < {high}");
    }

    fn continued_fraction_compute<'a, I>(items: &'a mut I) -> Rational
    where
        I: Iterator<Item = &'a u64>,
    {
        let first = items.next().unwrap();
        continued_fraction_compute_rec(*first, items)
    }

    fn continued_fraction_compute_rec<'a, I>(first: u64, items: &'a mut I) -> Rational
    where
        I: Iterator<Item = &'a u64>,
    {
        if let Some(item) = items.next() {
            let frac = Rational::one() / continued_fraction_compute_rec(*item, items);
            first + frac
        } else {
            Rational::new(first, 1)
        }
    }

    fn continued_fraction_expand_r(
        a: Rational,
        b: Rational,
        include_a: bool,
        include_b: bool,
    ) -> Vec<u64> {
        if a > b {
            continued_fraction_expand_r(b, a, include_b, include_a)
        } else if a < b {
            let ceil_a_rational = a.ceil();
            let floor_b_rational = b.floor();
            let candidate_rational = if include_a || (ceil_a_rational > a) {
                ceil_a_rational
            } else {
                ceil_a_rational + 1
            };
            let candidate = candidate_rational.mixed_fraction().0 as u64;
            if candidate_rational <= floor_b_rational && (include_b || candidate_rational < b) {
                vec![candidate]
            } else {
                let floor_a_rational = a.floor();
                let floor_a = floor_a_rational.mixed_fraction().0 as u64;
                let inverted_upper_bound = Rational::one() / (b - floor_a_rational);
                if a <= floor_a_rational {
                    vec![floor_a, int_part(inverted_upper_bound.floor()) + 1]
                } else {
                    let mut result = continued_fraction_expand_r(
                        inverted_upper_bound,
                        Rational::one() / (a - floor_a_rational),
                        include_b,
                        include_a,
                    );
                    result.insert(0, floor_a);
                    result
                }
            }
        } else {
            panic!()
        }
    }

    fn int_part(r: Rational) -> u64 {
        r.mixed_fraction().0 as u64
    }

    #[test]
    fn unmap() {
        let mapped_zero = mdl_zero().mapped;
        let mapped_half = mdl_half().mapped;
        let between = (mapped_zero + mapped_half) / 2;
        info!("Unmap between: [{}]", unmap_probability(between));
    }

    #[test]
    fn test_closer() {
        let probability_tree = SparseProbabilityTree::new();
        let estimate = probability_tree.find(853553, 146446).expect("estimate");
        assert_eq!(estimate.probability(), Rational::new(134, 915));

        let probability_tree = SparseProbabilityTree::new();
        let estimate = probability_tree.find(8533, 1464).expect("estimate");
        assert_eq!(estimate.probability(), Rational::new(11, 75));
    }
}
