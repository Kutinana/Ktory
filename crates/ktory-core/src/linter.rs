use crate::ast::{eq_ci, FlowType, Script, StepId, StepKind};
use crate::{parse, Diagnostic, Severity, TagDeclarations};

pub fn lint(source: &str, declarations: Option<&TagDeclarations>) -> Vec<Diagnostic> {
    if source.trim().is_empty() {
        return Vec::new();
    }
    let file = match parse(source) {
        Ok(file) => file,
        Err(error) => {
            let line = error.line.max(1);
            let col = error.column.max(1);
            return vec![Diagnostic::new(
                Severity::Error,
                classify(&error.message),
                error.message,
                line,
                col,
            )
            .with_end(line, col + 1)];
        }
    };
    let mut output = Vec::new();
    unreachable(&file, &mut output);
    unreferenced(&file, &mut output);
    missing_translations(&file, &mut output);
    speakers(&file, &mut output);
    for block in &file.blocks {
        if !block.is_root && block.steps.is_empty() {
            warn(
                &mut output,
                "KTR_W006",
                format!("Section '=== {} ===' is empty.", block.label),
                block.start_line_number.max(1),
            );
        }
    }
    if let Some(declarations) = declarations {
        if !file.tag_check_disabled {
            crate::declarations::check_tags(&file, declarations, &mut output);
        }
    }
    output
}

fn classify(message: &str) -> &'static str {
    // ClassifyErrorCode uses ordinal case-insensitive substring comparison,
    // not Unicode lowercase folding (which would treat Kelvin K differently).
    let contains = |needle: &str| {
        let n = needle.chars().count();
        message.char_indices().any(|(offset, _)| {
            let text = &message[offset..];
            let end = text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
            eq_ci(&text[..end], needle)
        })
    };
    if message.starts_with("Unterminated raw text fence") {
        "KTR_E012"
    } else if ["#parallel", "#lane", "parallel and lane headers"]
        .iter()
        .any(|s| contains(s))
    {
        "KTR_E011"
    } else if contains("unrecognized control flow") {
        "KTR_E002"
    } else if contains("has no target specified") {
        "KTR_E003"
    } else if contains("target section") && contains("not found") {
        "KTR_E004"
    } else if contains("cannot be combined with an indented branch body") {
        "KTR_E006"
    } else if contains("decorator has no preceding anchor") {
        "KTR_E007"
    } else if contains("speaker") {
        "KTR_E008"
    } else if contains("forbidden block markdown") {
        "KTR_E009"
    } else if contains("duplicate section") || contains("already defined") {
        "KTR_E010"
    } else {
        "KTR_E001"
    }
}

fn warn(out: &mut Vec<Diagnostic>, code: &str, message: String, line: u32) {
    out.push(Diagnostic::new(Severity::Warning, code, message, line, 1));
}

fn unreachable(file: &Script, out: &mut Vec<Diagnostic>) {
    fn check(
        file: &Script,
        steps: &[StepId],
        context: &str,
        terminal_check: bool,
        out: &mut Vec<Diagnostic>,
    ) {
        let mut terminal = None;
        for &id in steps {
            let step = &file[id];
            if let Some(line) = terminal.filter(|_| terminal_check) {
                warn(out, "KTR_W001", format!("Unreachable code in {context}. Step at line {} appears after terminal control flow at line {line}.", step.line_number), step.line_number);
            } else if matches!(
                step.kind,
                StepKind::Flow {
                    flow_type: FlowType::Return | FlowType::End,
                    ..
                }
            ) {
                terminal = Some(step.line_number);
            }
            if let StepKind::Container { items, .. } = &step.kind {
                for &item in items {
                    check(file, &file[item].inline_steps, context, terminal_check, out);
                }
            }
        }
    }
    for block in &file.blocks {
        check(
            file,
            &block.steps,
            &format!("section '=== {} ==='", block.label),
            !block.is_root,
            out,
        );
    }
}

fn visit(file: &Script, ids: &[StepId], f: &mut impl FnMut(StepId)) {
    for &id in ids {
        f(id);
        if let StepKind::Container { items, .. } = &file[id].kind {
            for &item in items {
                visit(file, &file[item].inline_steps, f);
            }
        }
    }
}

fn unreferenced(file: &Script, out: &mut Vec<Diagnostic>) {
    let mut referenced = Vec::new();
    for block in &file.blocks {
        visit(file, &block.steps, &mut |id| {
            let step = &file[id];
            for &tag_id in &step.tags {
                let tag = &file[tag_id];
                if eq_ci(&tag.name, "track") {
                    if let Some((_, crate::ast::TagValue::String(name))) =
                        tag.named_args.iter().find(|(k, _)| eq_ci(k, "source"))
                    {
                        referenced.push(name.clone());
                    }
                }
            }
            if let StepKind::Flow {
                target_label: Some(name),
                ..
            } = &step.kind
            {
                referenced.push(name.clone());
            } else if let StepKind::Container { items, .. } = &step.kind {
                for &item in items {
                    if let Some(jump) = file[item].target_jump {
                        if let StepKind::Flow {
                            target_label: Some(name),
                            ..
                        } = &file[jump].kind
                        {
                            referenced.push(name.clone());
                        }
                    }
                }
            }
        });
    }
    for block in &file.blocks {
        if !block.is_root && !referenced.iter().any(|r| eq_ci(r, &block.label)) {
            warn(
                out,
                "KTR_W002",
                format!(
                    "Section '=== {} ===' is defined but never referenced.",
                    block.label
                ),
                block.start_line_number.max(1),
            );
        }
    }
}

fn missing_translations(file: &Script, out: &mut Vec<Diagnostic>) {
    for block in &file.blocks {
        let mut check = |variants: &[(String, String)], subject: &str, line: u32| {
            if !variants.iter().any(|(k, _)| !k.is_empty()) {
                return;
            }
            let lang = &block.languages;
            for (locale, role, code) in [
                (&lang.default_language, "default", "KTR_W003"),
                (&lang.primary_language, "fixed primary", "KTR_W013"),
                (&lang.secondary_language, "fixed secondary", "KTR_W014"),
            ] {
                let Some(locale) = locale else {
                    continue;
                };
                if role == "fixed secondary" && eq_ci(locale, "off") {
                    continue;
                }
                if variants
                    .iter()
                    .any(|(k, v)| eq_ci(k, locale) && !v.is_empty())
                    || (lang
                        .default_language
                        .as_ref()
                        .is_some_and(|s| eq_ci(s, locale))
                        && variants.iter().any(|(k, v)| k.is_empty() && !v.is_empty()))
                {
                    continue;
                }
                warn(out, code, format!("{subject} at line {line} in section '{}' is missing translation for {role} language '{locale}'.", block.label), line);
            }
        };
        fn scan(
            file: &Script,
            ids: &[StepId],
            check: &mut impl FnMut(&[(String, String)], &str, u32),
        ) {
            for &id in ids {
                let step = &file[id];
                match &step.kind {
                    StepKind::Text { text_variants, .. } => {
                        check(text_variants, "Dialogue line", step.line_number)
                    }
                    StepKind::Container { items, .. } => {
                        for &id in items {
                            let item = &file[id];
                            check(&item.label_variants, "Option item", item.line_number);
                            scan(file, &item.inline_steps, check);
                        }
                    }
                    _ => {}
                }
            }
        }
        scan(file, &block.steps, &mut check);
    }
}

fn speakers(file: &Script, out: &mut Vec<Diagnostic>) {
    if file.speakers.is_empty() {
        return;
    }
    let mut used = Vec::new();
    for block in &file.blocks {
        visit(file, &block.steps, &mut |id| {
            let step = &file[id];
            if let StepKind::Text {
                speaker: Some(name),
                ..
            } = &step.kind
            {
                if !name.is_empty() {
                    used.push((name.clone(), step.line_number));
                }
            }
        });
    }
    for sp in &file.speakers {
        if !used.iter().any(|(n, _)| {
            sp.id.as_ref().is_some_and(|id| eq_ci(id, n)) || sp.aliases.iter().any(|a| eq_ci(a, n))
        }) {
            let name = sp
                .id
                .as_deref()
                .or_else(|| sp.display_names.first().map(|(_, v)| v.as_str()))
                .unwrap_or("unknown");
            warn(
                out,
                "KTR_W004",
                format!(
                    "Speaker '{name}' declared at line {} is never used.",
                    sp.line_number
                ),
                sp.line_number,
            );
        }
    }
    let mut reported: Vec<(String, u32)> = Vec::new();
    for (name, line) in used {
        if !file.speakers.iter().any(|s| s.aliases.contains(&name))
            && !reported.iter().any(|(n, l)| *l == line && eq_ci(n, &name))
        {
            warn(
                out,
                "KTR_W005",
                format!("Speaker '{name}' is not declared in any @speaker definition."),
                line,
            );
            reported.push((name, line));
        }
    }
}
