use n0_error::stack_error;
use std::fmt::Debug;

mod bit_string;
mod natural;

pub use bit_string::{BitIterator, BitString, BitVecIterator, bit_vec_bits, prepend_bit};
pub use natural::U64Description;

pub trait Describe: Debug {
    type Real;
    fn bits(&self) -> impl Iterator<Item = bool>;
    fn length(&self) -> u64;
}

pub trait IntoDescribe {
    type D: Describe;
    fn into_describe(&self) -> Self::D;
}

pub trait Construct: Sized {
    fn construct<D: Describe<Real = Self>>(description: D) -> Result<Self, PrefixFreeError>;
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
