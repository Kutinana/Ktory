use std::cmp::Ordering;

include!("dotnet_data.rs");

fn map_scalar(c: char, table: &[(u32, u32, i32)]) -> char {
    let n = u32::from(c);
    let index = table.partition_point(|(_, end, _)| *end < n);
    if let Some(&(start, _, delta)) = table.get(index) {
        if n >= start {
            return char::from_u32(n.wrapping_add_signed(delta)).unwrap_or(c);
        }
    }
    c
}

fn includes(c: char, ranges: &[(u32, u32)]) -> bool {
    let n = c as u32;
    let index = ranges.partition_point(|(_, end)| *end < n);
    ranges.get(index).is_some_and(|(start, _)| n >= *start)
}

/// System.Char.IsLetter on a UTF-16 code unit, not a Unicode scalar.
pub fn letter(c: char) -> bool {
    includes(c, LETTER)
}

/// System.Char.IsDigit (the DecimalDigitNumber Unicode category).
pub fn digit(c: char) -> bool {
    includes(c, DIGIT)
}

/// .NET regex \w: letters, nonspacing marks, decimal digits, connector
/// punctuation. The engine indexes UTF-16 units, so no supplementary matches.
pub fn word(c: char) -> bool {
    includes(c, WORD)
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
    text.chars().map(|c| map_scalar(c, LOWER)).collect()
}

fn ordinal_upper(c: char) -> char {
    // OrdinalIgnoreCase excludes the long s / ASCII S equivalence that the
    // simple invariant upper mapping otherwise produces.
    if c == '\u{17f}' {
        c
    } else {
        map_scalar(c, UPPER)
    }
}

/// StringComparer.OrdinalIgnoreCase. Paired supplementary characters may have
/// a single scalar uppercase mapping of their own.
pub fn eq_ci(a: &str, b: &str) -> bool {
    a.chars()
        .map(ordinal_upper)
        .eq(b.chars().map(ordinal_upper))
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

/// Double.ToString(CultureInfo.InvariantCulture): shortest decimal that
/// round-trips to binary64, fixed notation for exponents -4 through 16.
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
    let exponential = format!("{value:e}");
    let (mantissa, exponent) = exponential.split_once('e').expect("exponential format");
    let exponent: i32 = exponent.parse().expect("integral exponent");
    if (-4..=16).contains(&exponent) {
        value.to_string()
    } else {
        format!(
            "{mantissa}E{}{:02}",
            if exponent < 0 { "-" } else { "+" },
            exponent.abs()
        )
    }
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
        assert_eq!(error.message, ".skippable requires 'enabled' to be a boolean; use .skippable(false, 1E-08) or .skippable(enabled=false, seconds=1E-08).");
    }
}
