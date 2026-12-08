//! Short float formatting for the size-constrained Reader build.

const BASE: u64 = 1_000_000_000;

fn push_digits(out: &mut String, mut value: u64, width: usize) {
    let mut digits = [b'0'; 20];
    let mut start = digits.len();
    loop {
        start -= 1;
        digits[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    let start = start.min(digits.len() - width);
    out.push_str(std::str::from_utf8(&digits[start..]).expect("decimal digits"));
}

// Write the exact binary value as an integer scaled by a power of ten. A
// binary64 mantissa times 5^1074 has at most 767 digits, or 86 base-10^9 limbs.
fn exact_decimal(value: f64) -> (String, i32) {
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let mut mantissa = bits & ((1 << 52) - 1);
    let mut power = exponent - 1075;
    if exponent == 0 {
        power = -1074;
    } else {
        mantissa |= 1 << 52;
    }
    if power < 0 {
        let zeros = mantissa.trailing_zeros().min((-power) as u32);
        mantissa >>= zeros;
        power += zeros as i32;
    }
    let scale = power.min(0);
    let (factor, chunk) = if power < 0 { (5u64, 12u32) } else { (2, 29) };
    let mut remaining = power.unsigned_abs();
    let mut limbs = [0u32; 86];
    limbs[0] = (mantissa % BASE) as u32;
    limbs[1] = (mantissa / BASE) as u32;
    let mut used = if limbs[1] == 0 { 1 } else { 2 };
    while remaining > 0 {
        let take = remaining.min(chunk);
        let multiplier = factor.pow(take);
        let mut carry = 0;
        for limb in &mut limbs[..used] {
            let product = u64::from(*limb) * multiplier + carry;
            *limb = (product % BASE) as u32;
            carry = product / BASE;
        }
        if carry > 0 {
            limbs[used] = carry as u32;
            used += 1;
        }
        remaining -= take;
    }
    let mut digits = String::with_capacity(used * 9);
    for (index, limb) in limbs[..used].iter().rev().enumerate() {
        push_digits(
            &mut digits,
            u64::from(*limb),
            if index == 0 { 0 } else { 9 },
        );
    }
    (digits, scale)
}

fn roundtrip(scratch: &mut String, coefficient: u64, scale: i32, value: f64) -> bool {
    scratch.clear();
    push_digits(scratch, coefficient, 0);
    scratch.push('e');
    if scale < 0 {
        scratch.push('-');
    }
    push_digits(scratch, u64::from(scale.unsigned_abs()), 0);
    scratch.parse::<f64>() == Ok(value)
}

fn candidate(
    digits: &str,
    scale: i32,
    count: usize,
    value: f64,
    scratch: &mut String,
) -> Option<(u64, i32)> {
    let (prefix, tail) = digits.split_at(count);
    let floor = prefix
        .bytes()
        .fold(0, |n, digit| n * 10 + u64::from(digit - b'0'));
    let power = scale + tail.len() as i32;
    let tail = tail.as_bytes();
    let round_up = tail.first().is_some_and(|&first| {
        first > b'5' || (first == b'5' && (floor % 2 != 0 || tail[1..].iter().any(|&b| b != b'0')))
    });
    let nearest = floor + u64::from(round_up);
    if roundtrip(scratch, nearest, power, value) {
        return Some((nearest, power));
    }
    // Near a power of two the interval of decimals rounding back to the
    // original has unequal widths, so the other neighbour can still succeed.
    let neighbour = floor + u64::from(!round_up);
    roundtrip(scratch, neighbour, power, value).then_some((neighbour, power))
}

pub(crate) fn shortest(value: f64) -> String {
    if value == 0.0 {
        return "0e0".into();
    }
    let (digits, scale) = exact_decimal(value);
    let mut scratch = String::with_capacity(24);
    let mut low = 1;
    let mut high = digits.len().min(17);
    // A decimal grid with more digits contains every point of the coarser
    // grid, so binary search finds the shortest round-tripping precision.
    while low < high {
        let middle = (low + high) / 2;
        if candidate(&digits, scale, middle, value, &mut scratch).is_some() {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    let (mut coefficient, mut power) =
        candidate(&digits, scale, low, value, &mut scratch).expect("binary64 roundtrip");
    while coefficient % 10 == 0 {
        coefficient /= 10;
        power += 1;
    }
    scratch.clear();
    push_digits(&mut scratch, coefficient, 0);
    power += scratch.len() as i32 - 1;
    if scratch.len() > 1 {
        scratch.insert(1, '.');
    }
    scratch.push('e');
    if power < 0 {
        scratch.push('-');
    }
    push_digits(&mut scratch, u64::from(power.unsigned_abs()), 0);
    scratch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_standard_digits_and_roundtrips() {
        let mut rng = 0x4d59_5df4_d0f3_3173u64;
        let check = |bits: u64| {
            let value = f64::from_bits(bits);
            if value.is_finite() {
                let text = shortest(value);
                assert_eq!(text.parse::<f64>().unwrap().to_bits(), bits);
                assert_eq!(text, crate::dotnet::shortest_standard(value), "{bits:#x}");
            }
        };
        for exponent in 1..2047 {
            let boundary = exponent << 52;
            for bits in [boundary - 1, boundary, boundary + 1] {
                let value = f64::from_bits(bits);
                let actual = shortest(value);
                // The standard formatter can choose one more digit at a
                // boundary. Both spellings must still give the original bits.
                assert_eq!(actual.parse::<f64>().unwrap().to_bits(), bits);
            }
        }
        for _ in 0..4096 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            check(rng >> 1);
        }
        for bits in [0, 1, 2, 0x7fefffffffffffff] {
            check(bits);
        }
    }
}
