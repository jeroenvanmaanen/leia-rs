use log::trace;

use crate::Describe;
use std::{
    collections::VecDeque,
    fmt::{Debug, Formatter, Write},
};

pub struct BitVecIterator {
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

pub fn bit_vec_bits(bit_strings: &Vec<BitString>) -> BitVecIterator {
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
pub struct BitString {
    bits: u128,
    count: u8,
}

impl BitString {
    pub fn new(bits: u128, count: u32) -> BitString {
        debug_assert!(count <= 128);
        BitString {
            bits,
            count: count as u8,
        }
    }

    pub fn bit_count(&self) -> u8 {
        self.count
    }

    pub fn bit(&self, i: usize) -> Option<bool> {
        trace!("Index: {i}");
        if i != 0 && i <= self.count as usize {
            let pos = self.count as usize - i;
            Some(((1 << pos) & self.bits) != 0)
        } else {
            None
        }
    }

    pub fn invert(&mut self) {
        self.bits ^= u128::MAX;
    }

    pub fn as_number(&self) -> u128 {
        self.try_as_number()
            .expect("Should have room for a leading bit")
    }

    pub fn try_as_number(&self) -> Option<u128> {
        if self.count < 128 {
            Some((1u128 << self.count) | self.bits)
        } else {
            None
        }
    }
}

pub struct BitIterator {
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

pub fn prepend_bit(bit: bool) -> impl FnMut(&BitString) -> BitIterator {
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

impl BitString {
    fn bit_iterator(&self) -> BitIterator {
        if self.count < 1 {
            BitIterator::new(0, 0)
        } else {
            BitIterator::new(self.bits, 1 << (self.count - 1))
        }
    }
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
