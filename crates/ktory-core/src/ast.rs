use crate::dotnet::{ordinal_ignore_case_key, with_ordinal_ignore_case_key};
use crate::json::Json;
use crate::{DiagnosticCode, DiagnosticParams};
use std::collections::{hash_map::Entry, HashMap};
use std::ops::{Index, IndexMut};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub message: String,
    pub line: u32,
    pub column: u32,
    pub code: DiagnosticCode,
    pub params: DiagnosticParams,
}
impl SyntaxError {
    pub fn new(message: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            code: DiagnosticCode::SyntaxError,
            params: DiagnosticParams::at(line),
        }
    }
    pub(crate) fn with_details(
        mut self,
        code: DiagnosticCode,
        mut params: DiagnosticParams,
    ) -> Self {
        params.line = self.params.line;
        self.code = code;
        self.params = params;
        self
    }
    pub fn full_message(&self) -> String {
        format!(
            "{} (Line: {}, Column: {})",
            self.message, self.line, self.column
        )
    }
}
impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.full_message())
    }
}
impl std::error::Error for SyntaxError {}

pub fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}
pub fn is_ws(c: char) -> bool {
    c.is_whitespace()
}
pub use crate::dotnet::{eq_ci, simple_upper};
pub fn builtin_tag(name: &str) -> bool {
    [
        "wait",
        "next",
        "duration",
        "skippable",
        "loop",
        "at",
        "clock",
        "defaultClock",
        "resetClock",
        "track",
        "stopTrack",
        "awaitTrack",
        "await",
    ]
    .iter()
    .any(|n| eq_ci(n, name))
}
pub(crate) fn set_ci<T>(map: &mut Vec<(String, T)>, key: String, value: T) {
    if let Some((_, v)) = map.iter_mut().find(|(k, _)| eq_ci(k, &key)) {
        *v = value;
    } else {
        map.push((key, value));
    }
}
pub fn get_ci<'a, T>(map: &'a [(String, T)], key: &str) -> Option<&'a T> {
    map.iter().find(|(k, _)| eq_ci(k, key)).map(|(_, v)| v)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TagId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpeakerId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AutoId(pub u32);
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SectionLanguages {
    pub default_language: Option<String>,
    pub primary_language: Option<String>,
    pub secondary_language: Option<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub label: String,
    pub is_root: bool,
    pub start_line_number: u32,
    pub end_line_number: u32,
    pub steps: Vec<StepId>,
    pub declared_languages: SectionLanguages,
    pub languages: SectionLanguages,
}
impl Block {
    pub(crate) fn new(label: String, line: u32, is_root: bool) -> Self {
        Self {
            label,
            is_root,
            start_line_number: line,
            end_line_number: 0,
            steps: vec![],
            declared_languages: SectionLanguages::default(),
            languages: SectionLanguages::default(),
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum TextSegment {
    Text { content: String, is_literal: bool },
    Tag(TagId),
    EndTag { name: String },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowType {
    Jump,
    Call,
    Return,
    Break,
    End,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionalBranch {
    pub expression: Option<String>,
    pub line_number: u32,
    pub column_number: u32,
    pub tags: Vec<TagId>,
    pub steps: Vec<StepId>,
    /// A half-open range in the containing choice's flat option list.
    pub choice_range: Option<(usize, usize)>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    Text {
        speaker: Option<String>,
        speaker_segments: Vec<TextSegment>,
        text_variants: Vec<(String, String)>,
        text_variant_segments: Vec<(String, Vec<TextSegment>)>,
        section: Option<BlockId>,
    },
    Directive {
        name: String,
    },
    Container {
        name: String,
        items: Vec<ItemId>,
        conditions: Vec<StepId>,
    },
    Conditional {
        branches: Vec<ConditionalBranch>,
    },
    Flow {
        flow_type: FlowType,
        target_label: Option<String>,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    pub tags: Vec<TagId>,
    pub line_number: u32,
    pub source_column: u32,
    pub lexical_auto_policy: Option<AutoId>,
}
impl Step {
    pub(crate) fn new(kind: StepKind, line_number: u32) -> Self {
        Self {
            kind,
            line_number,
            tags: vec![],
            source_column: 1,
            lexical_auto_policy: None,
        }
    }

    pub(crate) fn conditional_branches(&self) -> &[ConditionalBranch] {
        match &self.kind {
            StepKind::Conditional { branches } => branches,
            _ => &[],
        }
    }

    pub(crate) fn container_conditions(&self) -> &[StepId] {
        match &self.kind {
            StepKind::Container { conditions, .. } => conditions,
            _ => &[],
        }
    }

    pub(crate) fn container_items(&self) -> &[ItemId] {
        match &self.kind {
            StepKind::Container { items, .. } => items,
            _ => &[],
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerItem {
    pub id: String,
    pub marker: char,
    pub line_number: u32,
    pub section: Option<BlockId>,
    pub tags: Vec<TagId>,
    pub label_variants: Vec<(String, String)>,
    pub label_variant_segments: Vec<(String, Vec<TextSegment>)>,
    pub inline_steps: Vec<StepId>,
    pub target_jump: Option<StepId>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum TagValue {
    String(String),
    Bool(bool),
    Integer(i64),
    Number(f64),
    Parameterized(Box<ParameterizedValue>),
}
/// A named value, never a dispatched tag. Inner values must be scalar (D26).
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterizedValue {
    pub name: String,
    pub positional_args: Vec<TagValue>,
    pub named_args: Vec<(String, TagValue)>,
}
/// Match the identifier accepted before a parameterized argument's opening bracket.
pub fn valid_value_name(name: &str) -> bool {
    name.starts_with(crate::text::name_start) && name.chars().all(crate::text::name_char)
}

impl TagValue {
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Integer(v) => Some(*v as f64),
            Self::Number(v) => Some(*v),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tag {
    pub name: String,
    pub positional_args: Vec<TagValue>,
    pub named_args: Vec<(String, TagValue)>,
    pub duplicate_named_args: Vec<String>,
    pub source_range: (u32, u32, u32, u32),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Speaker {
    pub id: Option<String>,
    pub line_number: u32,
    pub default_tags: Vec<TagId>,
    pub aliases: Vec<String>,
    pub display_names: Vec<(String, String)>,
    pub display_name_segments: Vec<(String, Vec<TextSegment>)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct AutoPolicy {
    pub scope_block: BlockId,
    pub use_estimated_reading_time: bool,
    pub default_wait_seconds: f64,
}
#[derive(Debug, Default)]
struct LazySourceFingerprint {
    source: Option<Box<str>>,
    digest: OnceLock<String>,
}

impl LazySourceFingerprint {
    fn from_source(source: &str) -> Self {
        Self {
            source: Some(Box::from(source)),
            digest: OnceLock::new(),
        }
    }

    fn from_digest(digest: Option<String>) -> Self {
        let cell = OnceLock::new();
        if let Some(value) = digest {
            let _ = cell.set(value);
        }
        Self {
            source: None,
            digest: cell,
        }
    }

    fn get(&self) -> Option<&str> {
        if let Some(digest) = self.digest.get() {
            return Some(digest.as_str());
        }
        let source = self.source.as_deref()?;
        Some(
            self.digest
                .get_or_init(|| crate::sha256::hex_digest_normalized_newlines(source))
                .as_str(),
        )
    }

    #[cfg(test)]
    fn is_computed(&self) -> bool {
        self.digest.get().is_some()
    }
}

impl Clone for LazySourceFingerprint {
    fn clone(&self) -> Self {
        if let Some(digest) = self.digest.get() {
            Self::from_digest(Some(digest.clone()))
        } else {
            Self {
                source: self.source.clone(),
                digest: OnceLock::new(),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Script {
    pub project: Option<crate::project::ProjectLayout>,
    source_fingerprint: LazySourceFingerprint,
    pub default_lang: Option<String>,
    pub has_explicit_default_lang: bool,
    pub has_localization: bool,
    pub tag_check_disabled: bool,
    pub metadata: Vec<(String, String)>,
    pub blocks: Vec<Block>,
    pub steps: Vec<Step>,
    pub items: Vec<ContainerItem>,
    pub tags: Vec<Tag>,
    pub speakers: Vec<Speaker>,
    pub auto_policies: Vec<AutoPolicy>,
    pub speakers_by_alias: Vec<(String, SpeakerId)>,
    pub clock_declarations: Vec<(String, StepId)>,
    pub track_declarations: Vec<(String, StepId)>,
}

/// Built from the public AST when it is parsed, validated, or moved into a session.
/// The AST itself stays independent so callers may still assemble and edit it.
#[derive(Debug, Clone)]
pub(crate) struct SectionIndex(HashMap<String, BlockId>);

impl SectionIndex {
    pub(crate) fn new(script: &Script) -> Self {
        let mut index = Self(HashMap::with_capacity(script.blocks.len()));
        for (position, block) in script.blocks.iter().enumerate() {
            index.insert(&block.label, BlockId(position as u32));
        }
        index
    }

    pub(crate) fn insert(&mut self, label: &str, block: BlockId) -> Option<BlockId> {
        match self.0.entry(ordinal_ignore_case_key(label)) {
            Entry::Occupied(entry) => Some(*entry.get()),
            Entry::Vacant(entry) => {
                entry.insert(block);
                None
            }
        }
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }

    pub(crate) fn find(&self, label: &str) -> Option<BlockId> {
        with_ordinal_ignore_case_key(label, |key| self.0.get(key).copied())
    }
}
macro_rules! arena {
    ($id:ident,$ty:ty,$field:ident,$push:ident) => {
        impl Index<$id> for Script {
            type Output = $ty;
            fn index(&self, id: $id) -> &Self::Output {
                &self.$field[id.0 as usize]
            }
        }
        impl IndexMut<$id> for Script {
            fn index_mut(&mut self, id: $id) -> &mut Self::Output {
                &mut self.$field[id.0 as usize]
            }
        }
        impl Script {
            pub(crate) fn $push(&mut self, value: $ty) -> $id {
                let id = $id(self.$field.len() as u32);
                self.$field.push(value);
                id
            }
        }
    };
}
arena!(BlockId, Block, blocks, add_block);
arena!(StepId, Step, steps, add_step);
arena!(ItemId, ContainerItem, items, add_item);
arena!(TagId, Tag, tags, add_tag);
arena!(SpeakerId, Speaker, speakers, add_speaker);
arena!(AutoId, AutoPolicy, auto_policies, add_auto);
impl Default for Script {
    fn default() -> Self {
        Self {
            project: None,
            source_fingerprint: LazySourceFingerprint::default(),
            default_lang: None,
            has_explicit_default_lang: false,
            has_localization: false,
            tag_check_disabled: false,
            metadata: vec![],
            blocks: vec![Block::new("root".into(), 0, true)],
            steps: vec![],
            items: vec![],
            tags: vec![],
            speakers: vec![],
            auto_policies: vec![],
            speakers_by_alias: vec![],
            clock_declarations: vec![],
            track_declarations: vec![],
        }
    }
}
impl Script {
    pub fn source_fingerprint(&self) -> Option<&str> {
        self.source_fingerprint.get()
    }

    pub fn set_source_fingerprint(&mut self, fingerprint: Option<String>) {
        self.source_fingerprint = LazySourceFingerprint::from_digest(fingerprint);
    }

    pub(crate) fn set_source_text(&mut self, source: &str) {
        self.source_fingerprint = LazySourceFingerprint::from_source(source);
    }

    #[cfg(test)]
    pub(crate) fn has_computed_source_fingerprint(&self) -> bool {
        self.source_fingerprint.is_computed()
    }

    /// Verify that every arena address and execution-relevant property still
    /// names the same thing. Only one text step may change its wording.
    pub(crate) fn same_dialogue_layout(&self, next: &Self) -> bool {
        if self.project_layout().is_some()
            || next.project_layout().is_some()
            || self.default_lang != next.default_lang
            || self.has_explicit_default_lang != next.has_explicit_default_lang
            || self.has_localization != next.has_localization
            || self.tag_check_disabled != next.tag_check_disabled
            || self.metadata != next.metadata
            || self.blocks != next.blocks
            || self.items != next.items
            || self.speakers != next.speakers
            || self.auto_policies != next.auto_policies
            || self.speakers_by_alias != next.speakers_by_alias
            || self.clock_declarations != next.clock_declarations
            || self.track_declarations != next.track_declarations
            || self.steps.len() != next.steps.len()
            || self.tags.len() != next.tags.len()
        {
            return false;
        }
        // Inline tags can move horizontally when the preceding prose changes.
        if !self.tags.iter().zip(&next.tags).all(|(a, b)| {
            a.name == b.name
                && a.positional_args == b.positional_args
                && a.named_args == b.named_args
                && a.duplicate_named_args == b.duplicate_named_args
                && a.source_range.0 == b.source_range.0
                && a.source_range.2 == b.source_range.2
        }) {
            return false;
        }
        let mut changed = false;
        for (a, b) in self.steps.iter().zip(&next.steps) {
            if a == b {
                continue;
            }
            if changed
                || a.tags != b.tags
                || a.line_number != b.line_number
                || a.source_column != b.source_column
                || a.lexical_auto_policy != b.lexical_auto_policy
            {
                return false;
            }
            let (
                StepKind::Text {
                    speaker,
                    section,
                    text_variants,
                    ..
                },
                StepKind::Text {
                    speaker: new_speaker,
                    section: new_section,
                    text_variants: new_variants,
                    ..
                },
            ) = (&a.kind, &b.kind)
            else {
                return false;
            };
            if speaker != new_speaker
                || section != new_section
                || text_variants.len() != new_variants.len()
                || !text_variants
                    .iter()
                    .zip(new_variants)
                    .all(|((lang, old), (new_lang, new))| {
                        lang == new_lang && old.is_empty() == new.is_empty()
                    })
            {
                return false;
            }
            changed = true;
        }
        changed
    }
    pub fn find_block(&self, label: &str) -> Option<BlockId> {
        self.blocks
            .iter()
            .position(|b| eq_ci(&b.label, label))
            .map(|i| BlockId(i as u32))
    }
    pub(crate) fn bind(&mut self) {
        self.bind_sections(true);
    }

    pub(crate) fn bind_for_analysis(&mut self) {
        // Static validation checks speaker defaults at their declarations.
        self.bind_sections(false);
    }

    pub(crate) fn speaker_alias_map(&self) -> HashMap<String, SpeakerId> {
        let mut map = HashMap::with_capacity(self.speakers_by_alias.len());
        for (alias, id) in &self.speakers_by_alias {
            map.entry(alias.clone()).or_insert(*id);
        }
        map
    }

    fn bind_sections(&mut self, inherit_defaults: bool) {
        let header = self.blocks[0].declared_languages.clone();
        let speaker_aliases = (inherit_defaults && !self.speakers_by_alias.is_empty())
            .then(|| self.speaker_alias_map());
        let mut inherited = Vec::new();
        for n in 0..self.blocks.len() {
            let id = BlockId(n as u32);
            let d = self[id].declared_languages.clone();
            self[id].languages = SectionLanguages {
                default_language: d.default_language.or_else(|| self.default_lang.clone()),
                primary_language: d
                    .primary_language
                    .or_else(|| header.primary_language.clone()),
                secondary_language: d
                    .secondary_language
                    .or_else(|| header.secondary_language.clone()),
            };
            for i in 0..self[id].steps.len() {
                self.bind_step(
                    self[id].steps[i],
                    id,
                    speaker_aliases.as_ref(),
                    &mut inherited,
                );
            }
        }
    }
    fn bind_step(
        &mut self,
        sid: StepId,
        block: BlockId,
        speaker_aliases: Option<&HashMap<String, SpeakerId>>,
        inherited: &mut Vec<TagId>,
    ) {
        let step = &mut self.steps[sid.0 as usize];
        if let StepKind::Text {
            speaker, section, ..
        } = &mut step.kind
        {
            *section = Some(block);
            if let Some(&speaker_id) = speaker_aliases
                .zip(speaker.as_deref())
                .and_then(|(aliases, name)| aliases.get(name))
            {
                let defaults = &self.speakers[speaker_id.0 as usize].default_tags;
                if !defaults.is_empty() {
                    inherited.clear();
                    for &id in defaults {
                        let default = &self.tags[id.0 as usize];
                        if !step
                            .tags
                            .iter()
                            .any(|local| eq_ci(&self.tags[local.0 as usize].name, &default.name))
                        {
                            let tag = default.clone();
                            inherited.push(TagId(self.tags.len() as u32));
                            self.tags.push(tag);
                        }
                    }
                    if !inherited.is_empty() {
                        inherited.append(&mut step.tags);
                        std::mem::swap(&mut step.tags, inherited);
                    }
                }
            }
        }
        for i in 0..self[sid].conditional_branches().len() {
            for j in 0..self[sid].conditional_branches()[i].steps.len() {
                self.bind_step(
                    self[sid].conditional_branches()[i].steps[j],
                    block,
                    speaker_aliases,
                    inherited,
                );
            }
        }
        for i in 0..self[sid].container_items().len() {
            let item = self[sid].container_items()[i];
            self[item].section = Some(block);
            for j in 0..self[item].inline_steps.len() {
                self.bind_step(
                    self[item].inline_steps[j],
                    block,
                    speaker_aliases,
                    inherited,
                );
            }
        }
    }
    /// Validate a freshly assembled script with bound sections and effective tags,
    /// then derive its lexical AUTO policies for execution.
    pub fn validate_bound_script(&mut self) -> Result<(), SyntaxError> {
        crate::validator::validate_bound_arguments(self)?;
        crate::validator::validate_bound_inline_segments(self)?;
        self.validate_with_sections(&SectionIndex::new(self))
    }

    pub(crate) fn validate_with_sections(
        &mut self,
        sections: &SectionIndex,
    ) -> Result<(), SyntaxError> {
        crate::validator::validate(self, sections)?;
        self.bind_auto();
        Ok(())
    }

    pub(crate) fn bind_auto(&mut self) {
        for n in 0..self.blocks.len() {
            let id = BlockId(n as u32);
            let mut policy = None;
            for i in 0..self[id].steps.len() {
                self.bind_step_auto(self[id].steps[i], id, &mut policy);
            }
        }
    }
    fn bind_step_auto(&mut self, sid: StepId, block: BlockId, policy: &mut Option<AutoId>) {
        match &self[sid].kind {
            StepKind::Directive { name } if eq_ci(name, "AUTO") => {
                let wait = self[sid]
                    .tags
                    .iter()
                    .find(|t| eq_ci(&self[**t].name, "wait"))
                    .map(|t| &self[*t]);
                let seconds = wait
                    .and_then(|t| get_ci(&t.named_args, "seconds"))
                    .and_then(TagValue::number);
                let auto = AutoPolicy {
                    scope_block: block,
                    use_estimated_reading_time: wait.is_some() && seconds.is_none(),
                    default_wait_seconds: seconds.unwrap_or(0.),
                };
                *policy = Some(self.add_auto(auto));
            }
            StepKind::Directive { name } if eq_ci(name, "AUTO_END") => *policy = None,
            _ => {}
        }
        self[sid].lexical_auto_policy = *policy;
        for i in 0..self[sid].conditional_branches().len() {
            let mut branch_policy = *policy;
            for j in 0..self[sid].conditional_branches()[i].steps.len() {
                self.bind_step_auto(
                    self[sid].conditional_branches()[i].steps[j],
                    block,
                    &mut branch_policy,
                );
            }
        }
        for i in 0..self[sid].container_items().len() {
            let item = self[sid].container_items()[i];
            if let Some(jump) = self[item].target_jump {
                self[jump].lexical_auto_policy = *policy;
            }
            let mut branch_policy = *policy;
            for j in 0..self[item].inline_steps.len() {
                self.bind_step_auto(self[item].inline_steps[j], block, &mut branch_policy);
            }
        }
    }
    pub fn dump_json(&self) -> Json {
        Dump::new(self).file()
    }
    pub fn dump(&self) -> Json {
        self.dump_json()
    }
}
fn obj<const N: usize>(fields: [(&str, Json); N]) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn opt(s: &Option<String>) -> Json {
    s.as_ref().map_or(Json::Null, |v| Json::String(v.clone()))
}
fn num(n: f64) -> Json {
    if n.is_nan() {
        Json::from("NaN")
    } else if n.is_infinite() {
        Json::from(if n < 0. { "-Infinity" } else { "Infinity" })
    } else {
        Json::Number(n.to_string())
    }
}
fn ord(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
fn sorted<T>(map: &[(String, T)]) -> Vec<(&String, &T)> {
    let mut entries: Vec<_> = map.iter().map(|(k, v)| (k, v)).collect();
    entries.sort_by(|(a, _), (b, _)| ord(a, b));
    entries
}
fn strings(map: &[(String, String)]) -> Json {
    Json::Array(
        sorted(map)
            .into_iter()
            .map(|(k, v)| Json::Array(vec![Json::from(k.as_str()), Json::from(v.as_str())]))
            .collect(),
    )
}
fn segments(script: &Script, map: &[(String, Vec<TextSegment>)]) -> Json {
    Json::Array(
        sorted(map)
            .into_iter()
            .map(|(k, v)| Json::Array(vec![Json::from(k.as_str()), segment_list(script, v)]))
            .collect(),
    )
}
fn segment_list(script: &Script, values: &[TextSegment]) -> Json {
    let tagged = values
        .iter()
        .any(|s| !matches!(s, TextSegment::Text { .. }));
    Json::Array(
        values
            .iter()
            .map(|s| match s {
                TextSegment::Text {
                    content,
                    is_literal,
                } => {
                    let mut fields = vec![
                        ("content".into(), content.as_str().into()),
                        ("isLiteral".into(), (*is_literal).into()),
                    ];
                    if tagged {
                        fields.push(("kind".into(), "text".into()));
                    }
                    Json::Object(fields)
                }
                TextSegment::Tag(id) => {
                    let Json::Object(mut fields) = tag_json(&script[*id]) else {
                        unreachable!()
                    };
                    fields.push(("kind".into(), "tag".into()));
                    Json::Object(fields)
                }
                TextSegment::EndTag { name } => {
                    obj([("kind", "endTag".into()), ("name", name.as_str().into())])
                }
            })
            .collect(),
    )
}
fn language(l: &SectionLanguages) -> Json {
    obj([
        ("defaultLanguage", opt(&l.default_language)),
        ("primaryLanguage", opt(&l.primary_language)),
        ("secondaryLanguage", opt(&l.secondary_language)),
    ])
}
fn arg(v: &TagValue) -> Json {
    match v {
        TagValue::String(s) => Json::from(s.as_str()),
        TagValue::Bool(b) => Json::from(*b),
        TagValue::Integer(n) => Json::Number(n.to_string()),
        TagValue::Number(n) => num(*n),
        TagValue::Parameterized(v) => {
            obj(argument_fields(&v.name, &v.positional_args, &v.named_args))
        }
    }
}

pub(crate) fn argument_fields(
    name: &str,
    positional: &[TagValue],
    named: &[(String, TagValue)],
) -> [(&'static str, Json); 3] {
    [
        ("name", name.into()),
        (
            "positionalArgs",
            Json::Array(positional.iter().map(arg).collect()),
        ),
        (
            "namedArgs",
            Json::Object(named.iter().map(|(k, v)| (k.clone(), arg(v))).collect()),
        ),
    ]
}
struct Dump<'a> {
    script: &'a Script,
    blocks: Vec<Option<String>>,
    steps: Vec<Option<String>>,
    auto: Vec<Option<String>>,
    speakers: Vec<Option<String>>,
}
fn reference(paths: &mut [Option<String>], index: u32, path: &str) -> Option<Json> {
    let slot = &mut paths[index as usize];
    if let Some(p) = slot {
        Some(Json::from(p.as_str()))
    } else {
        *slot = Some(path.into());
        None
    }
}
impl<'a> Dump<'a> {
    fn new(script: &'a Script) -> Self {
        Self {
            script,
            blocks: vec![None; script.blocks.len()],
            steps: vec![None; script.steps.len()],
            auto: vec![None; script.auto_policies.len()],
            speakers: vec![None; script.speakers.len()],
        }
    }
    fn file(&mut self) -> Json {
        let f = self.script;
        let mut blocks: Vec<_> = f.blocks.iter().enumerate().collect();
        blocks.sort_by(|(_, a), (_, b)| ord(&a.label, &b.label));
        let blocks = Json::Array(
            blocks
                .into_iter()
                .enumerate()
                .map(|(i, (id, b))| {
                    Json::Array(vec![
                        Json::from(b.label.as_str()),
                        self.block(BlockId(id as u32), &format!("$.ast.blocks[{i}][1]")),
                    ])
                })
                .collect(),
        );
        let clocks = Json::Array(
            sorted(&f.clock_declarations)
                .into_iter()
                .enumerate()
                .map(|(i, (k, &v))| {
                    Json::Array(vec![
                        Json::from(k.as_str()),
                        self.step(v, &format!("$.ast.clockDeclarations[{i}][1]")),
                    ])
                })
                .collect(),
        );
        let root = self.block(BlockId(0), "$.ast.rootBlock");
        let speakers = Json::Array(
            (0..f.speakers.len())
                .map(|i| self.speaker(SpeakerId(i as u32), &format!("$.ast.speakers[{i}]")))
                .collect(),
        );
        let aliases = Json::Array(
            sorted(&f.speakers_by_alias)
                .into_iter()
                .enumerate()
                .map(|(i, (k, &v))| {
                    Json::Array(vec![
                        Json::from(k.as_str()),
                        self.speaker(v, &format!("$.ast.speakersByAlias[{i}][1]")),
                    ])
                })
                .collect(),
        );
        let tracks = Json::Array(
            sorted(&f.track_declarations)
                .into_iter()
                .enumerate()
                .map(|(i, (k, &v))| {
                    Json::Array(vec![
                        Json::from(k.as_str()),
                        self.step(v, &format!("$.ast.trackDeclarations[{i}][1]")),
                    ])
                })
                .collect(),
        );
        obj([
            ("blocks", blocks),
            ("clockDeclarations", clocks),
            ("defaultLang", opt(&f.default_lang)),
            (
                "hasExplicitDefaultLang",
                Json::from(f.has_explicit_default_lang),
            ),
            ("hasLocalization", Json::from(f.has_localization)),
            ("metadata", strings(&f.metadata)),
            ("rootBlock", root),
            (
                "sourceFingerprint",
                f.source_fingerprint().map_or(Json::Null, Json::from),
            ),
            ("speakers", speakers),
            ("speakersByAlias", aliases),
            ("tagCheckDisabled", Json::from(f.tag_check_disabled)),
            ("trackDeclarations", tracks),
        ])
    }
    fn block(&mut self, id: BlockId, path: &str) -> Json {
        if let Some(r) = reference(&mut self.blocks, id.0, path) {
            return r;
        }
        let b = &self.script[id];
        obj([
            ("declaredLanguages", language(&b.declared_languages)),
            ("endLineNumber", Json::from(b.end_line_number)),
            ("isRoot", Json::from(b.is_root)),
            ("label", Json::from(b.label.as_str())),
            ("languages", language(&b.languages)),
            ("startLineNumber", Json::from(b.start_line_number)),
            ("steps", self.step_list(&b.steps, &format!("{path}.steps"))),
        ])
    }
    fn step_list(&mut self, ids: &[StepId], path: &str) -> Json {
        Json::Array(
            ids.iter()
                .enumerate()
                .map(|(i, &id)| self.step(id, &format!("{path}[{i}]")))
                .collect(),
        )
    }
    fn step(&mut self, id: StepId, path: &str) -> Json {
        if let Some(r) = reference(&mut self.steps, id.0, path) {
            return r;
        }
        let s = &self.script[id];
        // Evaluate recursive properties in ordinal camel-case order, matching reflection traversal.
        let mut props = vec![];
        if let StepKind::Conditional { branches } = &s.kind {
            props.push((
                "branches",
                Json::Array(
                    branches
                        .iter()
                        .enumerate()
                        .map(|(i, b)| {
                            obj([
                                (
                                    "choiceRange",
                                    b.choice_range.map_or(Json::Null, |(start, end)| {
                                        Json::Array(vec![start.into(), end.into()])
                                    }),
                                ),
                                ("columnNumber", b.column_number.into()),
                                ("expression", opt(&b.expression)),
                                ("lineNumber", b.line_number.into()),
                                (
                                    "steps",
                                    self.step_list(
                                        &b.steps,
                                        &format!("{path}.branches[{i}].steps"),
                                    ),
                                ),
                                ("tags", self.tags(&b.tags)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        if !s.container_conditions().is_empty() {
            props.push((
                "conditions",
                self.step_list(s.container_conditions(), &format!("{path}.conditions")),
            ));
        }
        if let StepKind::Flow { flow_type, .. } = &s.kind {
            props.push(("flowType", Json::from(format!("{flow_type:?}"))));
        }
        props.extend([
            ("guardColumn", Json::from(s.source_column)),
            ("guardCondition", Json::Null),
            ("guardExpressionSource", Json::Null),
            (
                "isLoop",
                Json::from(s.tags.iter().any(|t| eq_ci(&self.script[*t].name, "loop"))),
            ),
        ]);
        if let StepKind::Text { speaker, .. } = &s.kind {
            props.push((
                "isNarration",
                Json::from(speaker.as_ref().is_none_or(|v| v.trim().is_empty())),
            ));
        }
        if let StepKind::Container { items, .. } = &s.kind {
            props.push((
                "items",
                Json::Array(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, &item)| self.item(item, &format!("{path}.items[{i}]")))
                        .collect(),
                ),
            ));
        }
        let ap = s.lexical_auto_policy.map_or(Json::Null, |a| {
            self.policy(a, &format!("{path}.lexicalAutoPolicy"))
        });
        props.extend([
            ("lexicalAutoPolicy", ap),
            ("lineNumber", Json::from(s.line_number)),
        ]);
        match &s.kind {
            StepKind::Container { name, .. } | StepKind::Directive { name } => {
                props.push(("name", Json::from(name.as_str())))
            }
            StepKind::Text {
                speaker,
                speaker_segments,
                section,
                ..
            } => {
                props.push((
                    "section",
                    section.map_or(Json::Null, |b| self.block(b, &format!("{path}.section"))),
                ));
                props.push(("speaker", opt(speaker)));
                if !speaker_segments.is_empty() {
                    props.push((
                        "speakerSegments",
                        segment_list(self.script, speaker_segments),
                    ));
                }
            }
            _ => {}
        }
        props.push(("tags", self.tags(&s.tags)));
        match &s.kind {
            StepKind::Flow { target_label, .. } => props.push(("targetLabel", opt(target_label))),
            StepKind::Text {
                text_variant_segments,
                text_variants,
                ..
            } => {
                props.push((
                    "textVariantSegments",
                    segments(self.script, text_variant_segments),
                ));
                props.push(("textVariants", strings(text_variants)));
            }
            _ => {}
        }
        Json::Object(props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
    fn item(&mut self, id: ItemId, path: &str) -> Json {
        let x = &self.script[id];
        obj([
            ("guardColumn", Json::from(1u32)),
            ("guardCondition", Json::Null),
            ("guardExpressionSource", Json::Null),
            ("id", Json::from(x.id.as_str())),
            (
                "inlineSteps",
                self.step_list(&x.inline_steps, &format!("{path}.inlineSteps")),
            ),
            ("isOneTime", Json::from(x.marker == '*')),
            (
                "labelVariantSegments",
                segments(self.script, &x.label_variant_segments),
            ),
            ("labelVariants", strings(&x.label_variants)),
            ("lineNumber", Json::from(x.line_number)),
            ("marker", Json::from(x.marker.to_string())),
            (
                "section",
                x.section
                    .map_or(Json::Null, |b| self.block(b, &format!("{path}.section"))),
            ),
            ("tags", self.tags(&x.tags)),
            (
                "targetJump",
                x.target_jump
                    .map_or(Json::Null, |j| self.step(j, &format!("{path}.targetJump"))),
            ),
        ])
    }
    fn policy(&mut self, id: AutoId, path: &str) -> Json {
        if let Some(r) = reference(&mut self.auto, id.0, path) {
            return r;
        }
        let a = &self.script[id];
        obj([
            ("defaultWaitSeconds", num(a.default_wait_seconds)),
            ("enabled", Json::from(true)),
            (
                "scopeBlock",
                self.block(a.scope_block, &format!("{path}.scopeBlock")),
            ),
            (
                "useEstimatedReadingTime",
                Json::from(a.use_estimated_reading_time),
            ),
        ])
    }
    fn tags(&self, ids: &[TagId]) -> Json {
        Json::Array(ids.iter().map(|id| tag_json(&self.script[*id])).collect())
    }
    fn speaker(&mut self, id: SpeakerId, path: &str) -> Json {
        if let Some(r) = reference(&mut self.speakers, id.0, path) {
            return r;
        }
        let s = &self.script[id];
        let mut fields = vec![
            (
                "aliases",
                Json::Array(s.aliases.iter().map(|a| Json::from(a.as_str())).collect()),
            ),
            ("defaultTags", self.tags(&s.default_tags)),
            ("displayNames", strings(&s.display_names)),
            ("id", opt(&s.id)),
            ("lineNumber", Json::from(s.line_number)),
        ];
        if !s.display_name_segments.is_empty() {
            fields.push((
                "displayNameSegments",
                segments(self.script, &s.display_name_segments),
            ));
        }
        Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        )
    }
}
fn tag_json(t: &Tag) -> Json {
    let (l, c, el, ec) = t.source_range;
    obj([
        (
            "duplicateNamedArgs",
            Json::Array(
                t.duplicate_named_args
                    .iter()
                    .map(|d| Json::from(d.as_str()))
                    .collect(),
            ),
        ),
        ("name", Json::from(t.name.as_str())),
        (
            "namedArgs",
            Json::Array(
                sorted(&t.named_args)
                    .into_iter()
                    .map(|(k, v)| Json::Array(vec![Json::from(k.as_str()), arg(v)]))
                    .collect(),
            ),
        ),
        (
            "positionalArgs",
            Json::Array(t.positional_args.iter().map(arg).collect()),
        ),
        (
            "sourceRange",
            obj([
                ("item1", Json::from(l)),
                ("item2", Json::from(c)),
                ("item3", Json::from(el)),
                ("item4", Json::from(ec)),
            ]),
        ),
    ])
}
