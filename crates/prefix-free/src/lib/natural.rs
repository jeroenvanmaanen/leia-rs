use n0_error::e;
use std::collections::VecDeque;
use std::fmt::{Debug, Formatter, Write};

use log::trace;

use crate::{Construct, IntoDescribe, PrefixFreeError};

use super::Describe;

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
        let number_length = self.number.length();
        let number = (self.number.bits | 1 << number_length) - 1;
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
            .flat_map(prepend(false))
            .chain((prepend(true))(&self.number))
    }
    fn length(&self) -> u64 {
        let length_bits: u64 = self.lengths.iter().map(Describe::length).sum();
        length_bits + self.number.length() + self.lengths.len() as u64 + 1
    }
}

fn prepend(bit: bool) -> impl FnMut(&BitString) -> BitIterator {
    move |bit_string| {
        let mut bits = bit_string.bits;
        let count = bit_string.count;
        let leading_bit = 1 << count;
        if bit {
            bits |= leading_bit;
        } else {
            bits &= leading_bit - 1;
        }
        BitIterator {
            bits,
            mask: leading_bit,
        }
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
        let length_string = BitString {
            bits: length as u128,
            count: length_of_length as u8,
        };
        bit_strings.insert(0, length_string);
        length = length_of_length;
    }
    (bit_strings.into_boxed_slice(), number)
}

struct BitVecIterator {
    bit_iterators: VecDeque<BitIterator>,
    current: BitIterator,
    closed: bool,
}

impl Iterator for BitVecIterator {
    type Item = bool;
    fn next(&mut self) -> Option<bool> {
        if self.closed {
            return None;
        }
        loop {
            if let Some(b) = self.current.next() {
                return Some(b);
            }
            if let Some(it) = self.bit_iterators.pop_front() {
                self.current = it;
            } else {
                self.closed = true;
                return None;
            }
        }
    }
}

fn bit_vec_bits(bit_strings: &Vec<BitString>) -> BitVecIterator {
    let mut bit_iterators = VecDeque::new();
    for bit_string in bit_strings.iter() {
        bit_iterators.push_back(bit_string.bit_iterator());
    }
    let first = BitIterator { bits: 0, mask: 0 };
    BitVecIterator {
        bit_iterators,
        current: first,
        closed: false,
    }
}

impl Describe for Vec<BitString> {
    type Real = Vec<BitString>;
    fn bits(&self) -> impl Iterator<Item = bool> {
        bit_vec_bits(self)
    }

    fn length(&self) -> u64 {
        self.iter().map(BitString::length).sum()
    }
}

#[derive(Clone, Copy)]
struct BitString {
    bits: u128,
    count: u8,
}

impl BitString {
    fn new(bits: u128, count: u32) -> BitString {
        debug_assert!(count <= 128);
        BitString {
            bits,
            count: count as u8,
        }
    }
    // fn bit(&self, i: usize) -> Result<bool> {
    //     trace!("Index: {i}");
    //     debug_assert!(i < self.count as usize);
    //     if i != 0 && i <= self.count as usize {
    //         let pos = self.count as usize - i;
    //         Ok(((1 << pos) & self.bits) != 0)
    //     } else {
    //         Err(anyhow!("Invalid index in bit-string: {i}"))
    //     }
    // }
}

struct BitIterator {
    bits: u128,
    mask: u128,
}

impl BitIterator {
    fn new(bits: u128, mask: u128) -> Self {
        BitIterator { bits, mask }
    }
}

impl Iterator for BitIterator {
    type Item = bool;

    fn next(&mut self) -> Option<Self::Item> {
        if self.mask == 0 {
            return None;
        }
        let result = self.bits & self.mask != 0;
        self.mask >>= 1;
        Some(result)
    }
}

impl BitString {
    fn bit_iterator(&self) -> BitIterator {
        if self.count < 1 {
            BitIterator::new(0, 0)
        } else {
            BitIterator::new(self.bits, 1 << (self.count - 1))
        }
    }
    // fn invert(&mut self) {
    //     self.bits ^= u128::MAX;
    // }
}

impl Describe for BitString {
    type Real = BitString;
    fn bits(&self) -> impl Iterator<Item = bool> {
        self.bit_iterator()
    }
    fn length(&self) -> u64 {
        self.count as u64
    }
}

impl Debug for BitString {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        for bit in self.bit_iterator() {
            if bit {
                f.write_char('I')?;
            } else {
                f.write_char('O')?;
            }
        }
        f.write_fmt(format_args!("(#{})", self.count))?;
        Ok(())
    }
}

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
