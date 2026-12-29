use log::debug;
use prefix_free::Describe;

pub fn debug_matches_bits<D: Describe>(describe: &D) {
    let debug = format!("{:?}", describe);
    debug!("Formatted: {}", debug);
    let mut bits = describe.bits();
    for (i, c) in debug.chars().enumerate() {
        let bit = to_bit(c);
        if bit.is_some() {
            let b = bits.next();
            if bit != b {
                if let Some(b) = b {
                    debug!("           {:i$}{}", "", b as u8);
                } else {
                    debug!("           {:i$}$", "");
                }
            }
            assert_eq!(bit, b);
        } else if c.is_uppercase() {
            debug!("           {:i$}^", "");
            assert!(!c.is_uppercase());
        }
    }
}

fn to_bit(c: char) -> Option<bool> {
    if c == 'O' {
        Some(false)
    } else if c == 'I' {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::iter::empty;

    use log::debug;
    use test_log::test;

    use super::*;
    use prefix_free::*;

    #[test]
    fn test_debug_matches_bits() {
        debug!("");
        let b = BitString::new(0xFF31, 16);
        debug_matches_bits(&b);
    }

    #[test]
    fn test_u64_debug_matches_bits() {
        debug!("");
        for i in 0..=20 {
            let d = i.into_describe();
            debug_matches_bits(&d);
        }
    }

    #[test]
    fn test_default_bit_string() {
        debug!("");
        match BitString::construct(&mut empty()) {
            Ok(bit_string) => {
                debug!("Bit string: [{bit_string:?}]");
                assert_eq!(bit_string.length(), 0);
                assert_eq!(bit_string.bits().next(), None);
            }
            Err(e) => {
                panic!("Default reconstructed bit-string should be empty: [{e:?}]");
            }
        }
    }

    #[test]
    fn test_bit_string_with_context() {
        debug!("");
        match BitString::construct_from_context(&1, &mut empty()) {
            Ok(bit_string) => {
                panic!(
                    "Attempt to reconstruct bit-string with context `1` from empty iterator yields result: [{bit_string:?}]"
                );
            }
            Err(e) => {
                debug!(
                    "Attempt to reconstruct bit-string with context `1` from empty iterator fails appropriately: [{e:?}]"
                );
            }
        }
    }

    #[test]
    fn test_bit_strings() {
        debug!("");
        const TEST: u128 = 0xF25F;
        test_bit_string(TEST, 16, 16, Some(TEST | (1 << 16)));
        test_bit_string(TEST, 14, 16, Some((TEST >> 2) | (1 << 14)));
        test_bit_string(TEST, 8, 16, Some((TEST >> 8) | (1 << 8)));
        test_bit_string(TEST, 17, 16, None);
        test_bit_string(TEST, 129, 128, None);
    }

    fn test_bit_string(bits: u128, count: u8, supply: usize, expected: Option<u128>) {
        let all_bits = BitString::new(bits, supply as u32);
        let mut it = all_bits.bits().take(supply);
        match BitString::construct_from_context(&count, &mut it) {
            Ok(reconstructed) => {
                let n = reconstructed.as_number();
                debug!("Reconstructed: [{reconstructed:?}]: [{n}]");
                assert_eq!(Some(n), expected);
            }
            Err(e) => {
                debug!("Error: {:?}", e);
                assert!(expected.is_none());
            }
        }
    }
}
