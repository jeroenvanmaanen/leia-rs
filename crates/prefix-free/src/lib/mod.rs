use n0_error::{e, stack_error};
use std::{fmt::Debug, iter::IntoIterator};

mod bit_string;
mod natural;

pub use bit_string::{BitIterator, BitString, BitVecIterator, bit_vec_bits, prepend_bit};
pub use natural::U64Description;

pub trait Describe: Debug {
    fn bits(&self) -> impl Iterator<Item = bool>;
    fn length(&self) -> u64;
}

pub trait IntoDescribe {
    type D: Describe;
    fn into_describe(&self) -> Self::D;
}

pub trait Construct: Sized {
    type Context: Default;

    fn construct<I: IntoIterator<Item = bool>>(description: I) -> Result<Self, PrefixFreeError> {
        Self::construct_from_context(Self::Context::default(), description)
    }
    fn construct_from_context<I: IntoIterator<Item = bool>>(
        context: Self::Context,
        description: I,
    ) -> Result<Self, PrefixFreeError> {
        match Self::partial_construct(context, description) {
            Some(result) => result,
            None => Err(e!(PrefixFreeError::InsufficientBits)),
        }
    }
    fn partial_construct<I: IntoIterator<Item = bool>>(
        _context: Self::Context,
        _description: I,
    ) -> Option<Result<Self, PrefixFreeError>> {
        None
    }
}

#[stack_error(derive, add_meta)]
pub enum PrefixFreeError {
    InsufficientBits,
    Overflow,
}

pub fn show_bits<D: Describe>(describe: &D) -> String {
    let length = describe.length();
    let mut bits = describe.bits();
    let mut result = "".to_string();
    for _ in 0..length {
        if let Some(b) = bits.next() {
            if b {
                result.push('I');
            } else {
                result.push('O');
            }
        } else {
            result.push_str("...?");
            break;
        }
    }
    result
}

// The tests are in crate `prefix-free-tests`
