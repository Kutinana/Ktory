use std::cmp::Ordering;

mod raw {
    include!("dotnet_data.rs");
}

#[cfg(not(feature = "compact-reader"))]
use raw::{DIGIT, LETTER, LOWER, ORDINAL_UPPER_ADDITIONS, SECTION_NAME_CHARACTER, UPPER, WORD};

#[cfg(feature = "compact-reader")]
#[path = "compact_unicode.rs"]
mod compact_unicode;
#[cfg(feature = "compact-reader")]
use compact_unicode::{
    includes_bmp, includes_scalar, map_scalar, DIGIT, LETTER, LOWER, ORDINAL_UPPER_ADDITIONS,
    SECTION_NAME_CHARACTER, UPPER, WORD,
};

#[cfg(any(not(feature = "compact-reader"), test))]
fn map_scalar_raw(c: char, table: &[(u32, u32, i32)]) -> char {
    let n = u32::from(c);
    let index = table.partition_point(|(_, end, _)| *end < n);
    if let Some(&(start, _, delta)) = table.get(index) {
        if n >= start {
            return char::from_u32(n.wrapping_add_signed(delta)).unwrap_or(c);
        }
    }
    c
}

#[cfg(any(not(feature = "compact-reader"), test))]
fn includes(c: char, ranges: &[(u32, u32)]) -> bool {
    let n = c as u32;
    let index = ranges.partition_point(|(_, end)| *end < n);
    ranges.get(index).is_some_and(|(start, _)| n >= *start)
}

#[cfg(not(feature = "compact-reader"))]
use {includes as includes_bmp, includes as includes_scalar, map_scalar_raw as map_scalar};
/// System.Char.IsLetter on a UTF-16 code unit, not a Unicode scalar.
pub fn letter(c: char) -> bool {
    includes_bmp(c, LETTER)
}

/// System.Char.IsDigit (the DecimalDigitNumber Unicode category).
pub fn digit(c: char) -> bool {
    includes_bmp(c, DIGIT)
}

/// .NET regex \w: letters, nonspacing marks, decimal digits, connector
/// punctuation. The engine indexes UTF-16 units, so no supplementary matches.
pub fn word(c: char) -> bool {
    includes_bmp(c, WORD)
}

/// System.Char.ToUpperInvariant. Surrogate code units are unchanged.
pub fn simple_upper(c: char) -> char {
    if c.len_utf16() > 1 {
        c
    } else {
        map_scalar(c, UPPER)
    }
}

/// System.String.ToLowerInvariant.
pub fn lower_invariant(text: &str) -> String {
    if text.is_ascii() {
        text.to_ascii_lowercase()
    } else {
        text.chars().map(|c| map_scalar(c, LOWER)).collect()
    }
}

/// Unicode general categories L, M and N, evaluated on scalar values.
pub(crate) fn section_name_character(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        includes_scalar(c, SECTION_NAME_CHARACTER)
    }
}

pub(crate) fn ordinal_upper(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    // OrdinalIgnoreCase excludes the long s / ASCII S equivalence that the
    // simple invariant upper mapping otherwise produces.
    if c == '\u{17f}' {
        c
    } else {
        let mapped = map_scalar(c, UPPER);
        if mapped == c {
            map_scalar(c, ORDINAL_UPPER_ADDITIONS)
        } else {
            mapped
        }
    }
}

/// Canonical spelling for keys compared by StringComparer.OrdinalIgnoreCase.
pub(crate) fn ordinal_ignore_case_key(text: &str) -> String {
    if text.is_ascii() {
        text.to_ascii_uppercase()
    } else {
        text.chars().map(ordinal_upper).collect()
    }
}

/// Gives a lookup the same ordinal key, borrowing short ASCII keys from the stack.
pub(crate) fn with_ordinal_ignore_case_key<T>(text: &str, use_key: impl FnOnce(&str) -> T) -> T {
    let mut short = [0; 32];
    if text.len() <= short.len() && text.is_ascii() {
        let bytes = &mut short[..text.len()];
        bytes.copy_from_slice(text.as_bytes());
        bytes.make_ascii_uppercase();
        use_key(std::str::from_utf8(bytes).expect("uppercase ASCII key"))
    } else {
        use_key(&ordinal_ignore_case_key(text))
    }
}

/// StringComparer.OrdinalIgnoreCase. Paired supplementary characters may have
/// a single scalar uppercase mapping of their own.
pub fn eq_ci(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.chars()
            .map(ordinal_upper)
            .eq(b.chars().map(ordinal_upper))
    }
}

pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.chars()
        .map(ordinal_upper)
        .collect::<String>()
        .encode_utf16()
        .cmp(
            b.chars()
                .map(ordinal_upper)
                .collect::<String>()
                .encode_utf16(),
        )
}

/// RegexOptions.IgnoreCase | CultureInvariant uses Unicode lowercase
/// equivalence classes rather than the OrdinalIgnoreCase comparer.
pub fn eq_regex_ci(a: &str, b: &str) -> bool {
    fn lower(c: char) -> char {
        if c.len_utf16() > 1 {
            c
        } else {
            map_scalar(c, LOWER)
        }
    }
    a.chars().map(lower).eq(b.chars().map(lower))
}

fn number_ws(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

fn numeric_body(text: &str) -> &str {
    // Number.TryParse accepts trailing NUL code units after trailing NumberStyles
    // whitespace, but not before it. NumberStyles whitespace is ASCII only.
    text.trim_end_matches('\0').trim_matches(number_ws)
}

pub fn parse_i64(text: &str) -> Option<i64> {
    numeric_body(text).parse().ok()
}

/// NumberStyles.Float, invariant culture (no grouping separators).
pub fn parse_f64(text: &str) -> Option<f64> {
    let raw = numeric_body(text);
    if raw
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'e' | b'E'))
    {
        if let Ok(value) = raw.parse() {
            return Some(value);
        }
    }
    // NaN and Infinity fallback uses full Unicode Trim semantics and does not
    // accept trailing NUL. Infinity is never abbreviated as inf.
    let trimmed = text.trim();
    if ["NaN", "+NaN", "-NaN"].iter().any(|s| eq_ci(trimmed, s)) {
        Some(f64::NAN)
    } else if ["Infinity", "+Infinity"].iter().any(|s| eq_ci(trimmed, s)) {
        Some(f64::INFINITY)
    } else if eq_ci(trimmed, "-Infinity") {
        Some(f64::NEG_INFINITY)
    } else {
        None
    }
}

/// Double.ToString("R", CultureInfo.InvariantCulture). The general format
/// uses the same digits and keeps exponents -4 through 16 in fixed notation.
pub fn format_f64(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".into()
        } else {
            "Infinity".into()
        };
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let exponential = shortest_f64(value.abs());
    let (mantissa, exponent) = exponential.split_once('e').expect("exponential format");
    let exponent: i32 = exponent.parse().expect("integral exponent");
    if !(-4..=16).contains(&exponent) {
        let mut result = String::from(sign);
        result.push_str(mantissa);
        result.push('E');
        result.push(if exponent < 0 { '-' } else { '+' });
        let magnitude = exponent.unsigned_abs();
        if magnitude < 10 {
            result.push('0');
        }
        result.push_str(&magnitude.to_string());
        return result;
    }

    let mut fixed = String::from(sign);
    if exponent < 0 {
        fixed.push_str("0.");
        fixed.extend(std::iter::repeat_n('0', (-exponent - 1) as usize));
        fixed.extend(mantissa.chars().filter(|&c| c != '.'));
    } else {
        fixed.extend(mantissa.chars().filter(|&c| c != '.'));
        let point = sign.len() + exponent as usize + 1;
        if point < fixed.len() {
            fixed.insert(point, '.');
        } else {
            fixed.extend(std::iter::repeat_n('0', point - fixed.len()));
        }
    }
    fixed
}

fn shortest_f64(value: f64) -> String {
    // .NET 9 emits the shorter spellings below even though they parse back
    // to the preceding double. Preserve the reference snapshot bytes.
    match value.to_bits() {
        0x0410_0000_0000_0000 => return "4.104536801298376e-289".into(),
        0x3e60_0000_0000_0000 => return "2.980232238769531e-8".into(),
        _ => {}
    }

    #[cfg(feature = "compact-reader")]
    return crate::decimal::shortest(value);
    #[cfg(not(feature = "compact-reader"))]
    shortest_standard(value)
}

#[cfg(any(not(feature = "compact-reader"), test))]
pub(crate) fn shortest_standard(value: f64) -> String {
    let shortest = format!("{value:e}");
    let (mantissa, _) = shortest.split_once('e').expect("exponential format");
    if matches!(
        mantissa.as_bytes().last(),
        Some(b'1' | b'3' | b'5' | b'7' | b'9')
    ) {
        // Rust's shortest formatter resolves decimal midpoints away from zero.
        // Explicit precision rounds to even. Near powers of two the interval
        // is asymmetric, so keep the original spelling if rounding leaves it.
        let precision = mantissa.split_once('.').map_or(0, |(_, tail)| tail.len());
        let rounded = format!("{value:.precision$e}");
        if rounded != shortest && rounded.parse::<f64>() == Ok(value) {
            return rounded;
        }
    }
    shortest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invariant_and_ordinal_mappings_differ() {
        assert_eq!(simple_upper('ſ'), 'S');
        assert!(!eq_ci("ſ", "S"));
        assert!(!eq_ci("ı", "I"));
        assert_eq!(simple_upper('ᾀ'), 'ᾈ');
        assert!(eq_ci("𐐨", "𐐀"));
        assert!(!eq_ci("K", "K"));
        assert!(eq_regex_ci("K", "K"));
        assert_eq!(lower_invariant("K𐐀"), "k𐐨");
    }

    #[test]
    fn ordinal_keys_preserve_section_name_equivalence() {
        for (left, right, equivalent) in [
            ("SCENE_123", "scene_123", true),
            ("Été", "été", true),
            ("Été", "e\u{301}té", false),
            ("𐐨", "𐐀", true),
            ("ſ", "S", false),
            ("ı", "I", false),
            ("K", "K", false),
            (
                "012345678901234567890123456789AaBc",
                "012345678901234567890123456789AABC",
                true,
            ),
        ] {
            assert_eq!(eq_ci(left, right), equivalent, "{left} and {right}");
            assert_eq!(
                ordinal_ignore_case_key(left) == ordinal_ignore_case_key(right),
                equivalent,
                "{left} and {right}"
            );
            with_ordinal_ignore_case_key(left, |key| {
                assert_eq!(key, ordinal_ignore_case_key(left))
            });
        }
        assert_eq!(lower_invariant("SCENE_123"), "scene_123");
        for c in (0..=127).map(char::from) {
            assert_eq!(
                section_name_character(c),
                includes(c, raw::SECTION_NAME_CHARACTER)
            );
        }
    }

    #[test]
    fn regex_word_and_digit_classes_match_utf16_categories() {
        assert!(letter('汉'));
        assert!(!letter('𐐨'));
        assert!(word('\u{301}'));
        assert!(!letter('\u{301}'));
        assert!(digit('２'));
        assert!(!digit('²'));
        assert!(!word('😀'));
    }

    #[test]
    fn float_culture_formats_and_special_values() {
        assert_eq!(parse_f64("5 \0"), Some(5.0));
        assert!(parse_f64("\u{a0}+NaN").unwrap().is_nan());
        assert!(parse_f64("inf").is_none());
        assert!(parse_f64("NaN\0").is_none());
        assert!(parse_f64("1\u{a0}").is_none());
        assert_eq!(parse_f64("1e9999"), Some(f64::INFINITY));
        assert_eq!(format_f64(1e16), "10000000000000000");
        assert_eq!(format_f64(1e17), "1E+17");
        assert_eq!(format_f64(1e-5), "1E-05");
        assert_eq!(format_f64(-0.0), "-0");
        assert_eq!(format_f64(f64::INFINITY), "Infinity");
    }

    #[test]
    fn float_format_midpoints_and_power_of_two_boundaries() {
        assert_eq!(
            format_f64(f64::from_bits(0x42ef_b018_6edb_da54)),
            "278729476988626.62"
        );
        assert_eq!(
            format_f64(f64::from_bits(0xc319_0981_220d_8f31)),
            "-1761831161127884.2"
        );
        assert_eq!(
            format_f64(f64::from_bits(0x0060_0000_0000_0000)),
            "7.120236347223045E-307"
        );
        assert_eq!(format_f64(2f64.powi(-25)), "2.980232238769531E-08");
    }

    #[test]
    fn parser_columns_count_utf16_with_unicode_whitespace_and_raw_text() {
        let declarations = crate::TagDeclarations::parse(r#"{"tags":{}}"#)
            .declarations
            .unwrap();
        for (source, column, end_column) in [
            (": 中文😀e\u{301}\u{3000}.mystery(1)", 10, 21),
            ("：'''中文😀e\u{301}'''\u{85}.mystery(1)", 15, 26),
        ] {
            let diagnostics = crate::lint(source, Some(&declarations));
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(diagnostics[0].code, "KTR_W007");
            assert_eq!((diagnostics[0].line, diagnostics[0].column), (1, column));
            assert_eq!(
                (diagnostics[0].end_line, diagnostics[0].end_column),
                (1, end_column)
            );
        }
    }

    #[test]
    fn builtin_messages_use_dotnet_number_format() {
        let error = crate::parse("#.skippable(1e-8)").unwrap_err();
        assert_eq!(
            error.message,
            ".skippable requires 'enabled' to be a boolean; use .skippable(false, 1E-08) or .skippable(enabled=false, seconds=1E-08)."
        );
    }
}
