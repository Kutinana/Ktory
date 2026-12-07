use crate::json::Json;
use std::ops::{Index, IndexMut};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub message: String,
    pub line: u32,
    pub column: u32,
}
impl SyntaxError {
    pub fn new(message: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            message: message.into(),
            line,
            column,
        }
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
#[derive(Debug, Clone, Default)]
pub struct SectionLanguages {
    pub default_language: Option<String>,
    pub primary_language: Option<String>,
    pub secondary_language: Option<String>,
}
#[derive(Debug, Clone)]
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
#[derive(Debug, Clone)]
pub struct TextSegment {
    pub content: String,
    pub is_literal: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowType {
    Jump,
    Call,
    Return,
    Break,
    End,
}
#[derive(Debug, Clone)]
pub enum StepKind {
    Text {
        speaker: Option<String>,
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
    },
    Flow {
        flow_type: FlowType,
        target_label: Option<String>,
    },
}
#[derive(Debug, Clone)]
pub struct Step {
    pub kind: StepKind,
    pub tags: Vec<TagId>,
    pub line_number: u32,
    pub guard_column: u32,
    pub guard_condition: Option<String>,
    pub guard_expression_source: Option<String>,
    pub lexical_auto_policy: Option<AutoId>,
}
impl Step {
    pub(crate) fn new(kind: StepKind, line_number: u32) -> Self {
        Self {
            kind,
            line_number,
            tags: vec![],
            guard_column: 1,
            guard_condition: None,
            guard_expression_source: None,
            lexical_auto_policy: None,
        }
    }
}
#[derive(Debug, Clone)]
pub struct ContainerItem {
    pub id: String,
    pub marker: char,
    pub line_number: u32,
    pub section: Option<BlockId>,
    pub guard_column: u32,
    pub guard_condition: Option<String>,
    pub guard_expression_source: Option<String>,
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
#[derive(Debug, Clone, Default)]
pub struct Tag {
    pub name: String,
    pub positional_args: Vec<TagValue>,
    pub named_args: Vec<(String, TagValue)>,
    pub duplicate_named_args: Vec<String>,
    pub source_range: (u32, u32, u32, u32),
}
#[derive(Debug, Clone)]
pub struct Speaker {
    pub id: Option<String>,
    pub line_number: u32,
    pub default_tags: Vec<TagId>,
    pub aliases: Vec<String>,
    pub display_names: Vec<(String, String)>,
}
#[derive(Debug, Clone)]
pub struct AutoPolicy {
    pub scope_block: BlockId,
    pub use_estimated_reading_time: bool,
    pub default_wait_seconds: f64,
}
#[derive(Debug, Clone)]
pub struct Script {
    pub source_fingerprint: Option<String>,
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
            source_fingerprint: None,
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
    pub fn find_block(&self, label: &str) -> Option<BlockId> {
        self.blocks
            .iter()
            .position(|b| eq_ci(&b.label, label))
            .map(|i| BlockId(i as u32))
    }
    pub(crate) fn bind(&mut self) {
        let header = self.blocks[0].declared_languages.clone();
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
            let steps = self[id].steps.clone();
            self.bind_steps(&steps, id);
        }
    }
    fn bind_steps(&mut self, steps: &[StepId], block: BlockId) {
        for &sid in steps {
            match self[sid].kind.clone() {
                StepKind::Text { speaker, .. } => {
                    if let StepKind::Text { section, .. } = &mut self[sid].kind {
                        *section = Some(block);
                    }
                    if let Some(s) = speaker {
                        if let Some((_, speaker_id)) =
                            self.speakers_by_alias.iter().find(|(a, _)| *a == s)
                        {
                            let defaults = self[*speaker_id].default_tags.clone();
                            let local = self[sid].tags.clone();
                            let mut tags = vec![];
                            for tid in defaults {
                                if !local
                                    .iter()
                                    .any(|loc| eq_ci(&self[*loc].name, &self[tid].name))
                                {
                                    tags.push(self.add_tag(self[tid].clone()));
                                }
                            }
                            tags.extend(local);
                            self[sid].tags = tags;
                        }
                    }
                }
                StepKind::Container { items, .. } => {
                    for iid in items {
                        self[iid].section = Some(block);
                        self.bind_steps(&self[iid].inline_steps.clone(), block);
                    }
                }
                _ => {}
            }
        }
    }
    /// Validate a freshly assembled script with bound sections and effective tags,
    /// then derive its lexical AUTO policies for execution.
    pub fn validate_bound_script(&mut self) -> Result<(), SyntaxError> {
        crate::validator::validate(self)?;
        self.bind_auto();
        Ok(())
    }

    pub(crate) fn bind_auto(&mut self) {
        for n in 0..self.blocks.len() {
            let id = BlockId(n as u32);
            self.auto_steps(&self[id].steps.clone(), id, None);
        }
    }
    fn auto_steps(&mut self, steps: &[StepId], block: BlockId, mut policy: Option<AutoId>) {
        for &sid in steps {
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
                    policy = Some(self.add_auto(auto));
                }
                StepKind::Directive { name } if eq_ci(name, "AUTO_END") => policy = None,
                _ => {}
            }
            self[sid].lexical_auto_policy = policy;
            if let StepKind::Container { items, .. } = self[sid].kind.clone() {
                for iid in items {
                    if let Some(j) = self[iid].target_jump {
                        self[j].lexical_auto_policy = policy;
                    }
                    self.auto_steps(&self[iid].inline_steps.clone(), block, policy);
                }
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
fn segments(map: &[(String, Vec<TextSegment>)]) -> Json {
    Json::Array(
        sorted(map)
            .into_iter()
            .map(|(k, v)| {
                Json::Array(vec![
                    Json::from(k.as_str()),
                    Json::Array(
                        v.iter()
                            .map(|s| {
                                obj([
                                    ("content", Json::from(s.content.as_str())),
                                    ("isLiteral", Json::from(s.is_literal)),
                                ])
                            })
                            .collect(),
                    ),
                ])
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
    }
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
            ("sourceFingerprint", opt(&f.source_fingerprint)),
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
        if let StepKind::Flow { flow_type, .. } = &s.kind {
            props.push(("flowType", Json::from(format!("{flow_type:?}"))));
        }
        props.extend([
            ("guardColumn", Json::from(s.guard_column)),
            ("guardCondition", opt(&s.guard_condition)),
            ("guardExpressionSource", opt(&s.guard_expression_source)),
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
                speaker, section, ..
            } => {
                props.push((
                    "section",
                    section.map_or(Json::Null, |b| self.block(b, &format!("{path}.section"))),
                ));
                props.push(("speaker", opt(speaker)));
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
                props.push(("textVariantSegments", segments(text_variant_segments)));
                props.push(("textVariants", strings(text_variants)));
            }
            _ => {}
        }
        Json::Object(props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
    fn item(&mut self, id: ItemId, path: &str) -> Json {
        let x = &self.script[id];
        obj([
            ("guardColumn", Json::from(x.guard_column)),
            ("guardCondition", opt(&x.guard_condition)),
            ("guardExpressionSource", opt(&x.guard_expression_source)),
            ("id", Json::from(x.id.as_str())),
            (
                "inlineSteps",
                self.step_list(&x.inline_steps, &format!("{path}.inlineSteps")),
            ),
            ("isOneTime", Json::from(x.marker == '*')),
            ("labelVariantSegments", segments(&x.label_variant_segments)),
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
        Json::Array(
            ids.iter()
                .map(|id| {
                    let t = &self.script[*id];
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
                })
                .collect(),
        )
    }
    fn speaker(&mut self, id: SpeakerId, path: &str) -> Json {
        if let Some(r) = reference(&mut self.speakers, id.0, path) {
            return r;
        }
        let s = &self.script[id];
        obj([
            (
                "aliases",
                Json::Array(s.aliases.iter().map(|a| Json::from(a.as_str())).collect()),
            ),
            ("defaultTags", self.tags(&s.default_tags)),
            ("displayNames", strings(&s.display_names)),
            ("id", opt(&s.id)),
            ("lineNumber", Json::from(s.line_number)),
        ])
    }
}
