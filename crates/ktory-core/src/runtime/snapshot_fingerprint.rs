//! Streams the v1 fingerprint's canonical JSON directly into SHA-256.

use super::snapshot_json::quote_text;
use crate::ast::{Script, StepId, StepKind, TagId, TagValue, TextSegment};
use crate::dotnet::format_f64;
use crate::sha256::Sha256;
use std::fmt;

pub(super) fn fingerprint(script: &Script) -> String {
    let mut output = Fingerprint {
        output: BufferedHash::new(),
        first_field: true,
    };
    output.array(|output| {
        output.optional_text(script.source_fingerprint.as_deref());
        output.optional_text(script.default_lang.as_deref());
        output.boolean(script.has_explicit_default_lang);
        output.boolean(script.tag_check_disabled);
        output.array(|output| {
            for speaker in &script.speakers {
                let mut aliases: Vec<_> = speaker.aliases.iter().collect();
                aliases.sort_by(|a, b| ordinal(a, b));
                output.array(|output| {
                    output.optional_text(speaker.id.as_deref());
                    output.unsigned(speaker.line_number);
                    output.array(|output| {
                        for alias in aliases {
                            output.text(alias);
                        }
                    });
                    output.values(&speaker.display_names);
                    output.tags(script, &speaker.default_tags);
                    if !speaker.display_name_segments.is_empty() {
                        output.segments(script, &speaker.display_name_segments);
                    }
                });
            }
        });
        let mut blocks: Vec<_> = script.blocks.iter().collect();
        blocks.sort_by(|a, b| ordinal(&a.label, &b.label));
        output.array(|output| {
            for block in blocks {
                let languages = &block.declared_languages;
                output.array(|output| {
                    output.text(&block.label);
                    output.text(&block.label);
                    output.boolean(block.is_root);
                    output.unsigned(block.start_line_number);
                    output.unsigned(block.end_line_number);
                    output.optional_text(languages.default_language.as_deref());
                    output.optional_text(languages.primary_language.as_deref());
                    output.optional_text(languages.secondary_language.as_deref());
                    output.steps(script, &block.steps);
                });
            }
        });
    });
    output.output.finish()
}

fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a.cmp(b);
    }
    a.encode_utf16().cmp(b.encode_utf16())
}

pub(super) fn flow_kind(flow: crate::ast::FlowType) -> &'static str {
    use crate::ast::FlowType;
    match flow {
        FlowType::Jump => "flow Jump",
        FlowType::Call => "flow Call",
        FlowType::Return => "flow Return",
        FlowType::Break => "flow Break",
        FlowType::End => "flow End",
    }
}

pub(super) fn step_kind(kind: &StepKind) -> &'static str {
    match kind {
        StepKind::Text { .. } => "TextStep",
        StepKind::Directive { .. } => "DirectiveStep",
        StepKind::Container { .. } => "ContainerStep",
        StepKind::Conditional { .. } => "ConditionalStep",
        StepKind::Flow { flow_type, .. } => flow_kind(*flow_type),
    }
}

struct Fingerprint {
    output: BufferedHash,
    first_field: bool,
}

/// Coalesce JSON punctuation and short strings before feeding SHA-256.
struct BufferedHash {
    hash: Sha256,
    buffer: [u8; 4096],
    len: usize,
}

impl BufferedHash {
    fn new() -> Self {
        Self {
            hash: Sha256::new(),
            buffer: [0; 4096],
            len: 0,
        }
    }

    fn byte(&mut self, byte: u8) {
        if self.len == self.buffer.len() {
            self.flush();
        }
        self.buffer[self.len] = byte;
        self.len += 1;
    }

    fn bytes(&mut self, bytes: &[u8]) {
        if bytes.len() > self.buffer.len() - self.len {
            self.flush();
            if bytes.len() >= self.buffer.len() {
                self.hash.update(bytes);
                return;
            }
        }
        let end = self.len + bytes.len();
        self.buffer[self.len..end].copy_from_slice(bytes);
        self.len = end;
    }

    fn flush(&mut self) {
        self.hash.update(&self.buffer[..self.len]);
        self.len = 0;
    }

    fn finish(mut self) -> String {
        self.flush();
        self.hash.finish()
    }
}

impl fmt::Write for BufferedHash {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.bytes(text.as_bytes());
        Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        if c.is_ascii() {
            self.byte(c as u8);
            Ok(())
        } else {
            self.write_str(c.encode_utf8(&mut [0; 4]))
        }
    }
}

impl Fingerprint {
    fn field(&mut self) {
        if self.first_field {
            self.first_field = false;
        } else {
            self.output.byte(b',');
        }
    }

    fn array(&mut self, fields: impl FnOnce(&mut Self)) {
        self.field();
        self.output.byte(b'[');
        self.first_field = true;
        fields(self);
        self.output.byte(b']');
        self.first_field = false;
    }

    fn text(&mut self, value: &str) {
        self.field();
        quote_text(&mut self.output, value).expect("hash writer is infallible");
    }

    fn boolean(&mut self, value: bool) {
        self.field();
        self.output.bytes(if value { b"true" } else { b"false" });
    }

    fn unsigned(&mut self, mut value: u32) {
        // A u32 has at most ten decimal digits in canonical JSON.
        let mut digits = [0; 10];
        let mut start = digits.len();
        loop {
            start -= 1;
            digits[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        self.field();
        self.output.bytes(&digits[start..]);
    }

    fn null(&mut self) {
        self.field();
        self.output.bytes(b"null");
    }

    fn optional_text(&mut self, value: Option<&str>) {
        if let Some(value) = value {
            self.text(value);
        } else {
            self.null();
        }
    }

    fn steps(&mut self, script: &Script, steps: &[StepId]) {
        self.array(|output| {
            for &step in steps {
                output.step(script, step);
            }
        });
    }

    fn step(&mut self, script: &Script, step: StepId) {
        let step = &script[step];
        self.array(|output| {
            output.text(step_kind(&step.kind));
            output.unsigned(step.line_number);
            output.null();
            output.tags(script, &step.tags);
            match &step.kind {
                StepKind::Text {
                    speaker,
                    speaker_segments,
                    text_variants,
                    text_variant_segments,
                    ..
                } => output.array(|output| {
                    output.optional_text(speaker.as_deref());
                    output.values(text_variants);
                    output.segments(script, text_variant_segments);
                    if !speaker_segments.is_empty() {
                        output.segment_list(script, speaker_segments);
                    }
                }),
                StepKind::Directive { name } => output.text(name),
                StepKind::Flow { target_label, .. } => {
                    output.optional_text(target_label.as_deref());
                }
                StepKind::Conditional { branches } => output.array(|output| {
                    for branch in branches {
                        output.array(|output| {
                            output.optional_text(branch.expression.as_deref());
                            output.unsigned(branch.line_number);
                            output.unsigned(branch.column_number);
                            output.tags(script, &branch.tags);
                            if let Some((start, end)) = branch.choice_range {
                                output.array(|output| {
                                    output.unsigned(start as u32);
                                    output.unsigned(end as u32);
                                });
                            } else {
                                output.null();
                            }
                            output.steps(script, &branch.steps);
                        });
                    }
                }),
                StepKind::Container {
                    name,
                    items,
                    conditions,
                } => output.array(|output| {
                    output.text(name);
                    output.array(|output| {
                        for &item in items {
                            let item = &script[item];
                            output.array(|output| {
                                output.text(item.marker.encode_utf8(&mut [0; 4]));
                                output.unsigned(item.line_number);
                                output.null();
                                output.tags(script, &item.tags);
                                output.values(&item.label_variants);
                                output.segments(script, &item.label_variant_segments);
                                if let Some(target) = item.target_jump {
                                    output.step(script, target);
                                } else {
                                    output.null();
                                }
                                output.steps(script, &item.inline_steps);
                            });
                        }
                    });
                    if !conditions.is_empty() {
                        output.steps(script, conditions);
                    }
                }),
            }
        });
    }

    fn tags(&mut self, script: &Script, tags: &[TagId]) {
        self.array(|output| {
            for &id in tags {
                let tag = &script[id];
                output.array(|output| {
                    output.text(&tag.name);
                    output.arguments(&tag.positional_args, &tag.named_args);
                });
            }
        });
    }

    fn values(&mut self, values: &[(String, String)]) {
        self.array(|output| {
            for (key, value) in values {
                output.array(|output| {
                    output.text(key);
                    output.text(value);
                });
            }
        });
    }

    fn segments(&mut self, script: &Script, segments: &[(String, Vec<TextSegment>)]) {
        self.array(|output| {
            for (key, values) in segments {
                output.array(|output| {
                    output.text(key);
                    output.segment_list(script, values);
                });
            }
        });
    }

    fn segment_list(&mut self, script: &Script, values: &[TextSegment]) {
        self.array(|output| {
            for part in values {
                output.array(|output| match part {
                    TextSegment::Text {
                        content,
                        is_literal,
                    } => {
                        output.text(content);
                        output.boolean(*is_literal);
                    }
                    TextSegment::Tag(id) => {
                        output.text("tag");
                        output.tags(script, std::slice::from_ref(id));
                    }
                    TextSegment::EndTag { name } => {
                        output.text("endTag");
                        output.text(name);
                    }
                });
            }
        });
    }

    fn arguments(&mut self, positional: &[TagValue], named: &[(String, TagValue)]) {
        self.array(|output| {
            for value in positional {
                output.argument(value);
            }
        });
        self.array(|output| {
            for (key, value) in named {
                output.array(|output| {
                    output.text(key);
                    output.argument(value);
                });
            }
        });
    }

    fn argument(&mut self, value: &TagValue) {
        self.array(|output| match value {
            TagValue::Parameterized(value) => {
                output.text("Ktory.ParameterizedValue");
                output.text(&value.name);
                output.arguments(&value.positional_args, &value.named_args);
            }
            TagValue::String(value) => {
                output.text("System.String");
                output.text(value);
            }
            TagValue::Bool(value) => {
                output.text("System.Boolean");
                output.text(if *value { "True" } else { "False" });
            }
            TagValue::Integer(value) => {
                output.text("System.Int64");
                output.text(&value.to_string());
            }
            TagValue::Number(value) => {
                output.text("System.Double");
                output.text(&format_f64(*value));
            }
        });
    }
}

// Release matching deliberately excludes coordinates and arena IDs. Keep the v1
// whole-script writer above byte-for-byte stable for existing saves.
fn release_key(kind: &str, write: impl FnOnce(&mut Fingerprint)) -> String {
    let mut output = Fingerprint {
        output: BufferedHash::new(),
        first_field: true,
    };
    output.array(write);
    format!("{kind}:{}", output.output.finish())
}

impl Fingerprint {
    fn original(
        &mut self,
        script: &Script,
        values: &[(String, String)],
        segments: &[(String, Vec<TextSegment>)],
    ) {
        // Some scripts contain only explicitly localized text. In that case
        // there is no distinct source, so require all variants to match.
        if let Some((_, text)) = values.iter().find(|(locale, _)| locale.is_empty()) {
            self.text(text);
            if let Some((_, parts)) = segments.iter().find(|(locale, _)| locale.is_empty()) {
                self.segment_list(script, parts);
            }
        } else {
            self.values(values);
            self.segments(script, segments);
        }
    }
}

pub(super) fn option_key(script: &Script, id: crate::ast::ItemId) -> String {
    let item = &script[id];
    release_key(&format!("option {}", item.marker), |out| {
        out.tags(script, &item.tags);
        out.original(script, &item.label_variants, &item.label_variant_segments);
        if let Some(target) = item.target_jump {
            out.text(&step_key(script, target));
        }
    })
}

pub(super) fn step_key(script: &Script, id: StepId) -> String {
    let step = &script[id];
    let mut key = release_key(step_kind(&step.kind), |out| {
        out.tags(script, &step.tags);
        match &step.kind {
            StepKind::Text {
                speaker,
                speaker_segments,
                text_variants,
                text_variant_segments,
                ..
            } => {
                out.optional_text(speaker.as_deref());
                out.segment_list(script, speaker_segments);
                out.original(script, text_variants, text_variant_segments);
            }
            StepKind::Directive { name } => out.text(name),
            StepKind::Flow { target_label, .. } => out.optional_text(target_label.as_deref()),
            StepKind::Conditional { branches } => {
                for branch in branches {
                    out.array(|out| {
                        out.optional_text(branch.expression.as_deref());
                        out.tags(script, &branch.tags);
                        if let Some((start, end)) = branch.choice_range {
                            out.unsigned(start as u32);
                            out.unsigned(end as u32);
                        }
                    });
                }
            }
            StepKind::Container {
                name,
                items,
                conditions,
            } => {
                out.text(name);
                // A guarded menu binds conditions to exact option ranges.
                if !conditions.is_empty() {
                    for &item in items {
                        out.text(&option_key(script, item));
                    }
                    for &condition in conditions {
                        out.text(&step_key(script, condition));
                    }
                }
            }
        }
    });
    if let StepKind::Container {
        items, conditions, ..
    } = &step.kind
    {
        if conditions.is_empty() {
            // Keep the header and sorted option signatures separable so that
            // adding an option need not invalidate a pending menu.
            let mut options: Vec<_> = items.iter().map(|&id| option_key(script, id)).collect();
            options.sort_unstable();
            for option in options {
                key.push('/');
                key.push_str(&option);
            }
        }
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffered_hash_keeps_bytes_at_buffer_and_bypass_boundaries() {
        let block = vec![b'a'; 4095];
        let long_text = "𐐀◆日本語".repeat(1000);
        let mut hash = BufferedHash::new();
        hash.bytes(&block);
        hash.byte(b',');
        hash.byte(b'[');
        hash.bytes(long_text.as_bytes());
        hash.byte(b']');

        let mut expected = block;
        expected.extend_from_slice(b",[");
        expected.extend_from_slice(long_text.as_bytes());
        expected.push(b']');
        assert_eq!(hash.finish(), crate::sha256::hex_digest(&expected));
    }
}
