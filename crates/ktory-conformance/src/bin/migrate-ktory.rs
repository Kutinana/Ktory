use ktory_core::{Severity, SourceEdit, legacy_guard_edits, legacy_text_edits, lint};
use std::{env, fs, path::Path, process::ExitCode};

fn main() -> ExitCode {
    match run(env::args_os().skip(1).collect()) {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Preview,
    Write,
    Check,
}

fn run(args: Vec<std::ffi::OsString>) -> Result<u8, String> {
    let usage = "Usage: migrate-ktory [--write | --check] file.ktr ...\nWithout a flag, print one migrated script to stdout.";
    let [first, remaining @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let flag = first.to_str().unwrap_or_default();
    let (paths, mode) = match flag {
        "--help" | "-h" => {
            println!("{usage}");
            return Ok(0);
        }
        "--write" => (remaining, Mode::Write),
        "--check" => (remaining, Mode::Check),
        _ if args.len() == 1 && !flag.starts_with('-') => (args.as_slice(), Mode::Preview),
        _ => return Err(usage.into()),
    };
    if paths.is_empty() {
        return Err(usage.into());
    }

    let mut exit = 0;
    for path in paths.iter().map(Path::new) {
        let status = match process_file(path, mode) {
            Ok(clean) => u8::from(!clean),
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                2
            }
        };
        exit = exit.max(status);
    }
    Ok(exit)
}

fn process_file(path: &Path, mode: Mode) -> Result<bool, String> {
    let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let script = source.strip_prefix('\u{feff}').unwrap_or(&source);
    if matches!(mode, Mode::Check) {
        return Ok(check_script(path, script));
    }
    let (converted, notices) = migrate(script)?;
    for (line, notice) in notices {
        eprintln!("{}:{line} {notice}", path.display());
    }
    let bom = &source[..source.len() - script.len()];
    match mode {
        Mode::Preview => print!("{bom}{converted}"),
        Mode::Write if converted != script => {
            fs::write(path, format!("{bom}{converted}")).map_err(|e| e.to_string())?;
            println!("{}", path.display());
        }
        _ => {}
    }
    Ok(check_script(path, &converted))
}

fn check_script(path: &Path, script: &str) -> bool {
    let mut clean = true;
    let mut diagnostics = lint(script, None);
    diagnostics.sort_by_key(|diagnostic| (diagnostic.line, diagnostic.column));
    for diagnostic in diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
    {
        clean = false;
        eprintln!(
            "{}:{}:{} {} {}",
            path.display(),
            diagnostic.line,
            diagnostic.column,
            diagnostic.code,
            diagnostic.message
        );
    }
    clean
}

type MigrationNotices = Vec<(u32, &'static str)>;

fn migrate(source: &str) -> Result<(String, MigrationNotices), String> {
    let mut converted = source.to_owned();
    let mut guards = legacy_guard_edits(source);
    let notices = guards
        .iter()
        .filter_map(|edit| Some((edit.line, edit.notice?)))
        .collect();
    // A guarded menu and a guarded option inside it can produce overlapping
    // quick fixes. Re-scan after each batch of independent edits.
    while !guards.is_empty() {
        apply_edits(&mut converted, guards)?;
        guards = legacy_guard_edits(&converted);
    }
    let markup = legacy_text_edits(&converted);
    apply_edits(&mut converted, markup)?;
    Ok((converted, notices))
}

fn apply_edits(source: &mut String, edits: Vec<SourceEdit>) -> Result<(), String> {
    if edits.is_empty() {
        return Ok(());
    }
    let starts = line_starts(source);
    let mut replacements = edits
        .into_iter()
        .map(|edit| {
            let start = byte_at(source, &starts, edit.line, edit.column)?;
            let end = byte_at(source, &starts, edit.end_line, edit.end_column)?;
            if end < start {
                return Err("Migration produced an inverted source range.".into());
            }
            Ok((start, end, edit.replacement))
        })
        .collect::<Result<Vec<_>, String>>()?;
    replacements.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut previous = 0;
    let mut independent = Vec::new();
    for (start, end, replacement) in replacements {
        if start >= previous {
            independent.push((start, end, replacement));
            previous = end;
        }
    }
    for (start, end, replacement) in independent.into_iter().rev() {
        source.replace_range(start..end, &replacement);
    }
    Ok(())
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut bytes = text.bytes().enumerate().peekable();
    while let Some((i, byte)) = bytes.next() {
        if byte == b'\r' && bytes.peek().is_some_and(|&(_, b)| b == b'\n') {
            bytes.next();
            starts.push(i + 2);
        } else if matches!(byte, b'\r' | b'\n') {
            starts.push(i + 1);
        }
    }
    starts
}

fn byte_at(source: &str, starts: &[usize], line: u32, column: u32) -> Result<usize, String> {
    let range_error = || format!("Invalid migration position at {line}:{column}.");
    let index = line.checked_sub(1).ok_or_else(range_error)? as usize;
    let start = *starts.get(index).ok_or_else(range_error)?;
    let end = starts.get(index + 1).copied().unwrap_or(source.len());
    let line_text = source[start..end].trim_end_matches(['\r', '\n']);
    let mut remaining = column.checked_sub(1).ok_or_else(range_error)? as usize;
    for (offset, c) in line_text.char_indices() {
        if remaining == 0 {
            return Ok(start + offset);
        }
        remaining = remaining
            .checked_sub(c.len_utf16())
            .ok_or_else(range_error)?;
    }
    if remaining == 0 {
        Ok(start + line_text.len())
    } else {
        Err(range_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_nested_guards_and_preserves_fenced_text_and_crlf() {
        let legacy = concat!(
            "? {menu} #choice\r\n",
            "  * ? {key} [**Open**]\r\n",
            "    : 😀 '''raw\r\n",
            "? {literal} **raw**\r\n",
            "''' [鍵]{かぎ}\r\n",
            ": done\r\n",
        );
        let (converted, notices) = migrate(legacy).unwrap();
        assert!(notices.is_empty());
        assert_eq!(
            converted,
            concat!(
                "#choice\r\n",
                "  #if menu\r\n",
                "    #if key\r\n",
                "      * [<.b>Open</.b>]\r\n",
                "        : 😀 '''raw\r\n",
                "? {literal} **raw**\r\n",
                "''' <.ruby(\"かぎ\")>鍵</.ruby>\r\n",
                ": done\r\n",
            )
        );
        assert_eq!(migrate(&converted).unwrap().0, converted);
        assert!(ktory_core::parse(&converted).is_ok());
    }
}
