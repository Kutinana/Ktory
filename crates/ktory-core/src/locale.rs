pub(crate) fn primary_subtag(locale: &str) -> &str {
    locale.split(['-', '_']).next().unwrap_or_default()
}

pub(crate) fn normalize_locale(locale: &str) -> String {
    let mut parts = locale.split(['-', '_']);
    let primary = parts.next().unwrap_or_default();
    let mut normalized = primary.to_ascii_lowercase();
    let mut extension = primary.eq_ignore_ascii_case("x");
    let (mut script, mut region) = (false, false);
    for part in parts {
        normalized.push('-');
        extension |= part.len() == 1;
        if !extension && !script && !region && part.len() == 4 && ascii_letters(part) {
            script = true;
            normalized.push_str(&part[..1].to_ascii_uppercase());
            normalized.push_str(&part[1..].to_ascii_lowercase());
        } else if !extension && !region && part.len() == 2 && ascii_letters(part) {
            region = true;
            normalized.push_str(&part.to_ascii_uppercase());
        } else {
            region |= part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit());
            normalized.push_str(&part.to_ascii_lowercase());
        }
    }
    normalized
}

fn ascii_letters(part: &str) -> bool {
    part.bytes().all(|byte| byte.is_ascii_alphabetic())
}

// The caller has already tried the requested locale. Keep Traditional
// Chinese on the Traditional branch until the script's baseline is tried.
fn primary_fallbacks(locale: &str) -> [Option<&str>; 2] {
    let Some((primary, subtags)) = locale.split_once('-') else {
        return [None, None];
    };
    if primary == "zh" {
        let mut subtags = subtags.split('-');
        let first = subtags.next().unwrap_or_default();
        return match first {
            "Hant" if subtags.next().is_some() => [Some("zh-Hant"), None],
            "Hant" => [None, None],
            "TW" | "HK" | "MO" => [Some("zh-Hant"), None],
            "Hans" if subtags.next().is_some() => [Some("zh-Hans"), Some("zh")],
            "CN" | "SG" => [Some("zh-Hans"), Some("zh")],
            _ => [Some("zh"), None],
        };
    }
    [Some(primary), None]
}

pub(crate) fn locale_candidates(locale: &str) -> impl Iterator<Item = &str> {
    std::iter::once(locale).chain(primary_fallbacks(locale).into_iter().flatten())
}
