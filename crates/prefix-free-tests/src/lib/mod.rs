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
}
