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

const fn pack_bmp<const N: usize>(source: &[(u32, u32)]) -> [(u16, u16); N] {
    let mut entries = [(0, 0); N];
    let mut i = 0;
    while i < N {
        assert!(source[i].1 <= u16::MAX as u32);
        entries[i] = (source[i].0 as u16, source[i].1 as u16);
        i += 1;
    }
    entries
}

pub(super) const LETTER: &[(u16, u16)] = &pack_bmp::<{ raw::LETTER.len() }>(raw::LETTER);
pub(super) const DIGIT: &[(u16, u16)] = &pack_bmp::<{ raw::DIGIT.len() }>(raw::DIGIT);
pub(super) const WORD: &[(u16, u16)] = &pack_bmp::<{ raw::WORD.len() }>(raw::WORD);

pub(super) fn includes_bmp(c: char, table: &[(u16, u16)]) -> bool {
    let Ok(n) = u16::try_from(u32::from(c)) else {
        return false;
    };
    let index = table.partition_point(|&(_, end)| end < n);
    table.get(index).is_some_and(|&(start, _)| n >= start)
}

const SCALAR_START_BITS: u32 = 21;
const SCALAR_START_MASK: u32 = (1 << SCALAR_START_BITS) - 1;

const fn pack_scalar<const N: usize>(source: &[(u32, u32)]) -> [[u8; 5]; N] {
    let mut entries = [[0; 5]; N];
    let mut i = 0;
    while i < N {
        let (start, end) = source[i];
        let span = end - start;
        assert!(start <= SCALAR_START_MASK && span <= u16::MAX as u32);
        let [a, b, c, d, e, ..] =
            ((start as u64) | ((span as u64) << SCALAR_START_BITS)).to_le_bytes();
        entries[i] = [a, b, c, d, e];
        i += 1;
    }
    entries
}

pub(super) const SECTION_NAME_CHARACTER: &[[u8; 5]] =
    &pack_scalar::<{ raw::SECTION_NAME_CHARACTER.len() }>(raw::SECTION_NAME_CHARACTER);

pub(super) fn includes_scalar(c: char, table: &[[u8; 5]]) -> bool {
    let n = u32::from(c);
    let word = |[a, b, c, d, _]: [u8; 5]| u32::from_le_bytes([a, b, c, d]);
    let index = table.partition_point(|&entry| {
        let low = word(entry);
        let span = (low >> SCALAR_START_BITS) | (u32::from(entry[4]) << (32 - SCALAR_START_BITS));
        (low & SCALAR_START_MASK) + span < n
    });
    table
        .get(index)
        .is_some_and(|&entry| n >= (word(entry) & SCALAR_START_MASK))
}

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
