use n0_error::e;
use std::fmt::{Debug, Formatter};

use log::trace;

use crate::{BitString, Construct, IntoDescribe, PrefixFreeError, prepend_bit};

use super::Describe;

#[derive(Clone)]
pub struct U64Description {
    lengths: Box<[BitString]>,
    number: BitString,
}

impl IntoDescribe for u64 {
    type D = U64Description;

    fn into_describe(&self) -> Self::D {
        Into::<Self::D>::into(*self)
    }
}

impl Debug for U64Description {
    fn fmt(&self, fmt: &mut Formatter<'_>) -> std::fmt::Result {
        let number = self.number.as_number() - 1;
        fmt.write_fmt(format_args!("<u64:{}(#{}) ", number, self.length()))?;
        for length in &self.lengths {
            fmt.write_str("O/① ")?;
            fmt.write_fmt(format_args!("{:?}", length))?;
            fmt.write_str(": ")?;
        }
        fmt.write_str("I ")?;
        fmt.write_fmt(format_args!("{:?}", self.number))?;
        fmt.write_str(">")?;
        Ok(())
    }
}

impl Describe for U64Description {
    type Real = u64;
    fn bits(&self) -> impl Iterator<Item = bool> {
        self.lengths
            .iter()
            .flat_map(prepend_bit(false))
            .chain((prepend_bit(true))(&self.number))
    }
    fn length(&self) -> u64 {
        let length_bits: u64 = self.lengths.iter().map(Describe::length).sum();
        length_bits + self.number.length() + self.lengths.len() as u64 + 1
    }
}

impl Into<U64Description> for u64 {
    fn into(self) -> U64Description {
        let (lengths, number) = u64_to_bit_strings(self);
        U64Description { lengths, number }
    }
}

fn u64_to_bit_strings(n: u64) -> (Box<[BitString]>, BitString) {
    let bigger = n + 1;
    let mut length = bigger.ilog2();
    trace!("Bigger: {bigger}: ({length})");
    let number = BitString::new(bigger as u128, length);
    let mut bit_strings = vec![];
    while length >= 1 {
        let length_of_length = length.ilog2();
        trace!("Length of length: {length}: ({length_of_length})");
        let length_string = BitString::new(length as u128, length_of_length);
        bit_strings.insert(0, length_string);
        length = length_of_length;
    }
    (bit_strings.into_boxed_slice(), number)
}

const LEADING_BIT: u64 = 1 << (u64::BITS - 1);

impl Construct for u64 {
    fn construct<D: Describe<Real = Self>>(description: D) -> Result<Self, PrefixFreeError> {
        let mut bits = description.bits();
        let mut length = 0;
        loop {
            let is_number = bits.next().ok_or(e!(PrefixFreeError::InsufficientBits))?;
            trace!("Is number? {is_number}");
            let mut value = 1;
            for _ in 0..length {
                trace!("Value: [{value}]");
                let b = bits.next().ok_or(e!(PrefixFreeError::InsufficientBits))?;
                trace!("Next bit: {b}");
                if value >= LEADING_BIT {
                    return Err(e!(PrefixFreeError::Overflow));
                }
                value <<= 1;
                if b {
                    value |= 1;
                }
            }
            trace!("Final value: [{value}]");
            if is_number {
                return Ok(value - 1);
            }
            length = value;
            trace!("Loop");
        }
    }
}

// The tests are in crate `prefix-free-tests`
