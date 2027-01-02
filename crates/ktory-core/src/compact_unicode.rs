//! Packed ranges generated at compile time from the shared .NET tables.
use super::raw;

const DELTA_POOL: ([i32; 256], usize) = collect_deltas();
const DELTAS: [i32; DELTA_POOL.1] = {
    let mut values = [0; DELTA_POOL.1];
    let mut index = 0;
    while index < values.len() {
        values[index] = DELTA_POOL.0[index];
        index += 1;
    }
    values
};

const fn delta_index(values: &[i32], used: usize, delta: i32) -> usize {
    let mut index = 0;
    while index < used && values[index] != delta {
        index += 1;
    }
    index
}

const fn collect_deltas() -> ([i32; 256], usize) {
    let maps = [raw::UPPER, raw::LOWER, raw::ORDINAL_UPPER_ADDITIONS];
    let mut values = [0; 256];
    let mut used = 0;
    let mut map = 0;
    while map < maps.len() {
        let mut index = 0;
        while index < maps[map].len() {
            let delta = maps[map][index].2;
            if delta_index(&values, used, delta) == used {
                assert!(used < values.len());
                values[used] = delta;
                used += 1;
            }
            index += 1;
        }
        map += 1;
    }
    (values, used)
}

const CASE_START_BITS: u32 = 17;
const CASE_START_MASK: u32 = (1 << CASE_START_BITS) - 1;
const CASE_SPAN_MASK: u32 = (1 << 7) - 1;

const fn pack_case<const N: usize>(source: &[(u32, u32, i32)]) -> [u32; N] {
    let mut entries = [0; N];
    let mut i = 0;
    while i < N {
        let (start, end, delta) = source[i];
        let span = end - start;
        assert!(start <= CASE_START_MASK && span <= CASE_SPAN_MASK);
        let delta = delta_index(&DELTAS, DELTAS.len(), delta) as u32;
        entries[i] = start | (span << CASE_START_BITS) | (delta << 24);
        i += 1;
    }
    entries
}

pub(super) const UPPER: &[u32] = &pack_case::<{ raw::UPPER.len() }>(raw::UPPER);
pub(super) const LOWER: &[u32] = &pack_case::<{ raw::LOWER.len() }>(raw::LOWER);
pub(super) const ORDINAL_UPPER_ADDITIONS: &[u32] =
    &pack_case::<{ raw::ORDINAL_UPPER_ADDITIONS.len() }>(raw::ORDINAL_UPPER_ADDITIONS);

pub(super) fn map_scalar(c: char, table: &[u32]) -> char {
    let n = u32::from(c);
    let index = table.partition_point(|&entry| {
        let start = entry & CASE_START_MASK;
        let span = (entry >> CASE_START_BITS) & CASE_SPAN_MASK;
        start + span < n
    });
    if let Some(&entry) = table.get(index) {
        if n >= (entry & CASE_START_MASK) {
            let delta = DELTAS[(entry >> 24) as usize];
            return char::from_u32(n.wrapping_add_signed(delta)).unwrap_or(c);
        }
    }
    c
}

// A checkpoint per 16 ranges keeps lookups bounded. Within a block encode
// start gaps and lengths as unsigned base-128 deltas. Most fit in one byte.
// Letter, word, digit and section-name lookups share one decoder.
const BLOCK: usize = 16;
struct Packed<const B: usize, const N: usize> {
    index: [(u32, usize); B],
    data: [u8; N],
}

const fn pack<const B: usize, const N: usize>(source: &[(u32, u32)]) -> Packed<B, N> {
    let mut result = Packed {
        index: [(0, 0); B],
        data: [0; N],
    };
    let mut prev = 0;
    let mut pos = 0;
    let mut i = 0;
    while i < source.len() {
        let (start, end) = source[i];
        if i % BLOCK == 0 {
            result.index[i / BLOCK] = (prev, pos);
        }
        let mut part = 0;
        while part < 2 {
            let mut n = if part == 0 { start - prev } else { end - start };
            while n >= 128 {
                result.data[pos] = (n as u8) | 128;
                pos += 1;
                n >>= 7;
            }
            result.data[pos] = n as u8;
            pos += 1;
            part += 1;
        }
        prev = end + 1;
        i += 1;
    }
    result
}

#[derive(Clone, Copy)]
pub(super) struct Ranges {
    index: &'static [(u32, usize)],
    data: &'static [u8],
    count: usize,
}
macro_rules! ranges {
    ($name:ident) => {
        pub(super) const $name: Ranges = {
            const N: usize = raw::$name.len();
            const PACKED: Packed<{ N.div_ceil(BLOCK) }, { 3 * N }> = pack(raw::$name);
            Ranges {
                index: &PACKED.index,
                data: &PACKED.data,
                count: N,
            }
        };
    };
}
ranges!(LETTER);
ranges!(DIGIT);
ranges!(WORD);
ranges!(SECTION_NAME_CHARACTER);

fn next(data: &[u8], pos: &mut usize) -> u32 {
    let mut n = 0;
    let mut shift = 0;
    loop {
        let byte = data[*pos];
        *pos += 1;
        n |= u32::from(byte & 127) << shift;
        if byte < 128 {
            return n;
        }
        shift += 7;
    }
}

pub(super) fn includes_scalar(c: char, table: Ranges) -> bool {
    let n = u32::from(c);
    let block = table.index.partition_point(|&(start, _)| start <= n) - 1;
    let (mut prev, mut pos) = table.index[block];
    for _ in 0..BLOCK.min(table.count - block * BLOCK) {
        let start = prev + next(table.data, &mut pos);
        if start > n {
            return false;
        }
        prev = start + next(table.data, &mut pos) + 1;
        if n < prev {
            return true;
        }
    }
    false
}
pub(super) use includes_scalar as includes_bmp;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dotnet::{includes, map_scalar_raw};

    #[test]
    fn preserves_each_range_and_case_mapping() {
        for c in (0..=0x10ffff).filter_map(char::from_u32) {
            for (packed, raw) in [
                (UPPER, raw::UPPER),
                (LOWER, raw::LOWER),
                (ORDINAL_UPPER_ADDITIONS, raw::ORDINAL_UPPER_ADDITIONS),
            ] {
                assert_eq!(map_scalar(c, packed), map_scalar_raw(c, raw));
            }
            for (packed, raw) in [
                (LETTER, raw::LETTER),
                (DIGIT, raw::DIGIT),
                (WORD, raw::WORD),
            ] {
                assert_eq!(includes_bmp(c, packed), includes(c, raw));
            }
            assert_eq!(
                includes_scalar(c, SECTION_NAME_CHARACTER),
                includes(c, raw::SECTION_NAME_CHARACTER)
            );
        }
    }
}
