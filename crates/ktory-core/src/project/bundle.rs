use std::collections::{BTreeMap, HashMap};

use crate::ast::{
    get_ci, AutoId, BlockId, FlowType, ItemId, Script, SectionIndex, SpeakerId, StepId, StepKind,
    TagId, TagValue, TextSegment,
};
use crate::json::Json;
use crate::{DiagnosticAction, DiagnosticCode, DiagnosticParams, ProjectContext, SyntaxError};

pub(crate) const PROJECT_FILE: &str = "_project.ktr";

/// Paths use a project-relative, case-sensitive spelling with '/' separators.
#[derive(Debug, Clone, Default)]
pub struct ProjectBundle {
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTarget {
    pub file_path: String,
    pub section: Option<String>,
}

impl ProjectTarget {
    pub fn is_external(target: &str) -> bool {
        target.contains(['/', '.', '#', '\\'])
    }

    pub fn resolve(current_file: &str, target: &str) -> Result<Self, String> {
        let (file_path, section) = if Self::is_external(target) {
            let (path, section) = target
                .split_once('#')
                .map_or((target, None), |(path, section)| (path, Some(section)));
            (normalize_project_path(current_file, path)?, section)
        } else {
            (current_file.to_owned(), Some(target))
        };
        if section.is_some_and(|name| !crate::parser::section_name(name)) {
            return Err(format!("Invalid section name in '{target}'."));
        }
        Ok(Self {
            file_path,
            section: section.map(str::to_owned),
        })
    }
}

pub fn normalize_project_path(current_file: &str, path: &str) -> Result<String, String> {
    if path.is_empty()
        || path.ends_with('/')
        || path.contains(['\\', ':', '#'])
        || path.chars().any(char::is_control)
    {
        return Err(format!("Invalid project file path '{path}'."));
    }
    let parent = current_file
        .rsplit_once('/')
        .map_or("", |(parent, _)| parent);
    let mut parts: Vec<_> = if path.starts_with('/') || parent.is_empty() {
        Vec::new()
    } else {
        parent.split('/').collect()
    };
    for part in path.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!(
                        "Project file path '{path}' escapes the root directory."
                    ));
                }
            }
            part => parts.push(part),
        }
    }
    if path
        .rsplit('/')
        .next()
        .is_some_and(|part| matches!(part, "." | ".."))
    {
        return Err(format!("Invalid project file path '{path}'."));
    }
    let name = parts
        .last()
        .ok_or_else(|| format!("Invalid project file path '{path}'."))?;
    let mut result = parts.join("/");
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && extension.eq_ignore_ascii_case("ktr") => {}
        Some(_) => {
            return Err(format!(
                "Project file path '{path}' must use the .ktr extension."
            ))
        }
        None => result.push_str(".ktr"),
    }
    if result.eq_ignore_ascii_case(PROJECT_FILE) {
        return Err(format!(
            "'{PROJECT_FILE}' only contains project declarations."
        ));
    }
    Ok(result)
}

pub(crate) fn bundle_error(mut error: SyntaxError, path: Option<&str>) -> SyntaxError {
    if let Some(path) = path {
        error.params.path = Some(path.to_owned());
    }
    error
}

#[derive(Debug, Clone)]
struct File {
    path: String,
    root: BlockId,
    sections: SectionIndex,
    speakers: HashMap<String, SpeakerId>,
}

/// Source addresses and lookups for the linked project arenas. Block, step,
/// item and tag IDs remain unique throughout the session.
#[derive(Debug, Clone)]
pub struct ProjectLayout {
    files: Vec<File>,
    file_by_path: HashMap<String, usize>,
    block_files: Vec<usize>,
    step_files: Vec<usize>,
    tag_files: Vec<usize>,
    entry: BlockId,
    pub title: Vec<(String, String)>,
    has_defaults: bool,
}

impl ProjectLayout {
    pub fn entry_path(&self) -> &str {
        &self.files[0].path
    }

    pub fn entry(&self) -> BlockId {
        self.entry
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .map(|file| file.path.as_str())
            .chain(self.has_defaults.then_some(PROJECT_FILE))
    }

    pub(crate) fn block_path(&self, block: BlockId) -> &str {
        &self.files[self.block_files[block.0 as usize]].path
    }

    pub(crate) fn step_path(&self, step: StepId) -> &str {
        &self.files[self.step_files[step.0 as usize]].path
    }

    pub(crate) fn root(&self, block: BlockId) -> BlockId {
        self.files[self.block_files[block.0 as usize]].root
    }

    pub(crate) fn speaker(&self, block: BlockId, name: &str) -> Option<SpeakerId> {
        self.files[self.block_files[block.0 as usize]]
            .speakers
            .get(name)
            .copied()
    }

    pub(crate) fn find(&self, path: &str, section: &str) -> Option<BlockId> {
        self.files[*self.file_by_path.get(path)?]
            .sections
            .find(section)
    }

    pub(crate) fn target(&self, path: &str, target: &str) -> Option<BlockId> {
        let target = ProjectTarget::resolve(path, target).ok()?;
        self.find(
            &target.file_path,
            target.section.as_deref().unwrap_or("root"),
        )
    }

    pub(crate) fn track_target(&self, tag: TagId, target: &str) -> Option<BlockId> {
        self.target(&self.files[self.tag_files[tag.0 as usize]].path, target)
    }
}

struct Reference<'a> {
    name: &'a str,
    action: DiagnosticAction,
    line: u32,
}

fn references(script: &Script) -> impl Iterator<Item = Reference<'_>> {
    // A linked project puts the requested entry first. Definitions for
    // siblings belong to their own editor buffers.
    let steps = script.steps.iter().enumerate().take_while(|(i, _)| {
        script
            .project_layout()
            .is_none_or(|layout| layout.step_files[*i] == 0)
    });
    steps.flat_map(move |(_, step)| {
        let flow = match &step.kind {
            StepKind::Flow {
                flow_type: FlowType::Jump | FlowType::Call,
                target_label: Some(name),
            } => {
                let action = match &step.kind {
                    StepKind::Flow {
                        flow_type: FlowType::Call,
                        ..
                    } => DiagnosticAction::Call,
                    _ => DiagnosticAction::Jump,
                };
                Some(Reference {
                    name,
                    action,
                    line: step.line_number,
                })
            }
            _ => None,
        };
        flow.into_iter()
            .chain(step.tags.iter().filter_map(move |&id| {
                let tag = &script[id];
                let Some(TagValue::String(name)) = get_ci(&tag.named_args, "source") else {
                    return None;
                };
                crate::ast::eq_ci(&tag.name, "track").then_some(Reference {
                    name,
                    action: DiagnosticAction::Track,
                    line: step.line_number,
                })
            }))
    })
}

fn target_error(path: &str, reference: &Reference<'_>, message: String) -> SyntaxError {
    SyntaxError::new(message, reference.line, 1).with_details(
        DiagnosticCode::MissingSection,
        DiagnosticParams {
            path: Some(path.into()),
            target: Some(reference.name.into()),
            action: Some(reference.action),
            ..DiagnosticParams::at(reference.line)
        },
    )
}

impl ProjectBundle {
    fn header(&self) -> Result<Option<crate::parser::ProjectHeader>, SyntaxError> {
        self.files
            .get(PROJECT_FILE)
            .map(|source| {
                crate::parser::parse_project_header(source)
                    .map_err(|error| bundle_error(error, Some(PROJECT_FILE)))
            })
            .transpose()
    }

    pub fn declarations(&self) -> Result<Option<Script>, SyntaxError> {
        Ok(self.header()?.map(|h| h.script))
    }

    pub fn default_entry(&self, fallback: &str) -> Result<String, SyntaxError> {
        let declaration = self.header()?.and_then(|h| h.entry);
        Ok(declaration.unwrap_or_else(|| {
            if self.files.contains_key("main.ktr") {
                "main.ktr".to_owned()
            } else {
                fallback.to_owned()
            }
        }))
    }

    pub fn from_json(files: &Json) -> Result<Self, String> {
        let Json::Object(entries) = files else {
            return Err("Project files must map .ktr paths to source strings.".into());
        };
        let mut bundle = Self::default();
        for (path, source) in entries {
            let source = source
                .as_str()
                .ok_or_else(|| format!("Expected source text for '{path}'."))?;
            if bundle
                .files
                .insert(path.clone(), source.to_owned())
                .is_some()
            {
                return Err(format!("Duplicate project file '{path}'."));
            }
        }
        Ok(bundle)
    }

    /// Source symbols and resolved references for editors. Broken references
    /// leave their siblings available for navigation and completion.
    pub fn inspect(&self, current: &str) -> Json {
        self.inspect_source(current, true)
    }

    /// Importers only consume validation and metadata, never navigation.
    pub fn inspect_import(&self, current: &str) -> Json {
        self.inspect_source(current, false)
    }

    fn inspect_source(&self, current: &str, navigate: bool) -> Json {
        let entry = (current != PROJECT_FILE).then_some(current);
        let (header, result) = match self.header() {
            Ok(header) => {
                let header = header.unwrap_or_default();
                let result = if entry.is_none() && header.entry.is_none() {
                    Ok(None)
                } else {
                    self.link(&header, entry, None).map(Some)
                };
                (header, result)
            }
            Err(error) => (Default::default(), Err(error)),
        };
        let diagnostics = result
            .as_ref()
            .err()
            .map(Self::diagnostic)
            .into_iter()
            .collect();
        let mut fields = vec![
            (
                "tagCheckDisabled".into(),
                header.script.tag_check_disabled.into(),
            ),
            (
                "titles".into(),
                Json::Object(
                    header
                        .title
                        .into_iter()
                        .map(|(k, v)| (k, v.into()))
                        .collect(),
                ),
            ),
        ];
        if navigate {
            let linked = result.ok().flatten();
            let (symbols, definitions) = self.navigation(current, &header.script, linked);
            fields.push(("files".into(), Json::Array(symbols)));
            fields.push(("diagnostics".into(), Json::Array(diagnostics)));
            fields.push(("definitions".into(), Json::Array(definitions)));
        } else {
            fields.push(("diagnostics".into(), Json::Array(diagnostics)));
        }
        Json::Object(fields)
    }

    fn navigation(
        &self,
        current: &str,
        defaults: &Script,
        linked: Option<Script>,
    ) -> (Vec<Json>, Vec<Json>) {
        // If linking failed, the entry may still have valid references.
        let entry = linked.or_else(|| {
            let source = self
                .files
                .get(current)
                .filter(|_| current != PROJECT_FILE)?;
            ProjectContext::for_bundle(defaults).parse(source).ok()
        });
        // Reuse validated blocks. Only unreachable or broken files need the
        // recovering parser, which keeps partial sections available while editing.
        let mut sections = BTreeMap::new();
        if let Some(script) = &entry {
            if let Some(layout) = script.project_layout() {
                for (block, &file) in script.blocks.iter().zip(&layout.block_files) {
                    let list = sections
                        .entry(layout.files[file].path.as_str())
                        .or_insert_with(Vec::new);
                    if !block.is_root {
                        list.push(crate::parser::Section {
                            name: block.label.clone(),
                            start: block.start_line_number,
                            end: block.end_line_number,
                        });
                    }
                }
            }
        }
        for (path, source) in &self.files {
            if path != PROJECT_FILE {
                sections
                    .entry(path.as_str())
                    .or_insert_with(|| crate::parser::recover_sections(source));
            }
        }

        let mut definitions = Vec::new();
        if let Some(entry) = entry.as_ref().filter(|_| current != PROJECT_FILE) {
            for reference in references(entry) {
                let Ok(target) = ProjectTarget::resolve(current, reference.name) else {
                    continue;
                };
                let Some(symbols) = sections.get(target.file_path.as_str()) else {
                    continue;
                };
                let line = if let Some(section) = &target.section {
                    let Some(symbol) = symbols.iter().find(|s| crate::ast::eq_ci(&s.name, section))
                    else {
                        continue;
                    };
                    symbol.start
                } else {
                    1
                };
                definitions.push(Json::object([
                    ("line", reference.line.into()),
                    ("target", reference.name.into()),
                    ("filePath", target.file_path.into()),
                    ("targetLine", line.into()),
                ]));
            }
        }
        let symbols = sections
            .into_iter()
            .map(|(path, names)| {
                Json::object([
                    ("filePath", path.into()),
                    (
                        "sections",
                        Json::Array(
                            names
                                .into_iter()
                                .map(crate::parser::Section::dump)
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect();
        (symbols, definitions)
    }

    pub fn diagnostic(error: &SyntaxError) -> Json {
        Json::object([
            ("severity", 1.into()),
            ("code", error.code.as_str().into()),
            ("message", error.message.as_str().into()),
            ("line", error.line.into()),
            ("column", error.column.into()),
            (
                "filePath",
                error.params.path.as_deref().map_or(Json::Null, Json::from),
            ),
        ])
    }

    /// Compile the entry and the transitive closure of its static references.
    /// An explicit entry file takes precedence over the project declaration.
    pub fn compile(
        &self,
        entry_path: Option<&str>,
        entry_section: Option<&str>,
    ) -> Result<Script, SyntaxError> {
        self.link(
            &self.header()?.unwrap_or_default(),
            entry_path,
            entry_section,
        )
    }

    fn link(
        &self,
        header: &crate::parser::ProjectHeader,
        entry_path: Option<&str>,
        entry_section: Option<&str>,
    ) -> Result<Script, SyntaxError> {
        let entry_ref = Reference {
            name: entry_path.or(header.entry.as_deref()).unwrap_or("main.ktr"),
            action: DiagnosticAction::Entry,
            line: header.entry_line,
        };
        let entry_location = if entry_path.is_some() {
            entry_ref.name
        } else {
            PROJECT_FILE
        };
        let mut entry = resolve_external("", &entry_ref, entry_location)?;
        if let Some(section) = entry_section.filter(|section| !section.is_empty()) {
            entry.section = Some(section.to_owned());
        }

        let context = ProjectContext::for_bundle(&header.script);
        let mut paths = vec![entry.file_path.clone()];
        let mut parsed = HashMap::new();
        let mut index = 0;
        self.require_source(&entry.file_path, &entry_ref, entry_location)?;
        while let Some(path) = paths.get(index).cloned() {
            index += 1;
            if parsed.contains_key(&path) {
                continue;
            }
            let (file, sections) =
                crate::parser::parse_for_project_session(&self.files[&path], &context)
                    .map_err(|error| bundle_error(error, Some(&path)))?;
            for reference in references(&file) {
                if ProjectTarget::is_external(reference.name) {
                    let target = resolve_external(&path, &reference, &path)?;
                    self.require_source(&target.file_path, &reference, &path)?;
                    paths.push(target.file_path);
                }
            }
            parsed.insert(path, (file, sections));
        }
        let mut path_order: Vec<_> = parsed
            .keys()
            .filter(|path| **path != entry.file_path)
            .cloned()
            .collect();
        path_order.sort();
        path_order.insert(0, entry.file_path.clone());
        for path in &path_order {
            let (file, _) = &parsed[path];
            for reference in references(file) {
                let target = ProjectTarget::resolve(path, reference.name)
                    .map_err(|message| target_error(path, &reference, message))?;
                require_section(&parsed, &target, &reference, path)?;
            }
        }
        let local_entry = require_section(&parsed, &entry, &entry_ref, entry_location)?;
        let mut project = ProjectLayout {
            files: Vec::new(),
            file_by_path: HashMap::new(),
            block_files: Vec::new(),
            step_files: Vec::new(),
            tag_files: Vec::new(),
            entry: local_entry,
            title: header.title.clone(),
            has_defaults: self.files.contains_key(PROJECT_FILE),
        };
        let mut linked = Script {
            blocks: Vec::new(),
            ..Script::default()
        };
        let mut fingerprint = crate::sha256::Sha256::new();
        for path in path_order {
            let (file, _) = parsed.remove(&path).expect("parsed project path");
            hash_field(&mut fingerprint, &path);
            hash_field(
                &mut fingerprint,
                file.source_fingerprint.as_deref().unwrap_or_default(),
            );
            append_file(&mut linked, &mut project, path, file);
        }
        if let Some(defaults) = self.files.get(PROJECT_FILE) {
            hash_field(&mut fingerprint, PROJECT_FILE);
            hash_field(
                &mut fingerprint,
                &defaults.replace("\r\n", "\n").replace('\r', "\n"),
            );
        }
        linked.source_fingerprint = Some(fingerprint.finish());
        linked.project = Some(project);
        crate::validator::validate(&mut linked, &SectionIndex::new(&Script::default()))?;
        Ok(linked)
    }

    fn require_source<'a>(
        &'a self,
        path: &str,
        from: &Reference<'_>,
        origin: &str,
    ) -> Result<&'a str, SyntaxError> {
        self.files.get(path).map(String::as_str).ok_or_else(|| {
            let hint = self
                .files
                .keys()
                .find(|key| key.eq_ignore_ascii_case(path))
                .map_or_else(String::new, |key| {
                    format!(" The project contains '{key}' with different casing.")
                });
            target_error(
                origin,
                from,
                format!("Project file '{path}' was not found.{hint}"),
            )
        })
    }
}

fn resolve_external(
    current: &str,
    reference: &Reference<'_>,
    origin: &str,
) -> Result<ProjectTarget, SyntaxError> {
    let qualified;
    let target = if ProjectTarget::is_external(reference.name) {
        reference.name
    } else {
        qualified = format!("./{}", reference.name);
        &qualified
    };
    ProjectTarget::resolve(current, target)
        .map_err(|message| target_error(origin, reference, message))
}

fn require_section(
    files: &HashMap<String, (Script, SectionIndex)>,
    target: &ProjectTarget,
    from: &Reference<'_>,
    origin: &str,
) -> Result<BlockId, SyntaxError> {
    let name = target.section.as_deref().unwrap_or("root");
    files[&target.file_path].1.find(name).ok_or_else(|| {
        target_error(
            origin,
            from,
            format!("Section '{name}' was not found in '{}'.", target.file_path),
        )
    })
}

fn hash_field(hash: &mut crate::sha256::Sha256, text: &str) {
    hash.update(&(text.len() as u64).to_le_bytes());
    hash.update(text.as_bytes());
}

fn append_file(linked: &mut Script, project: &mut ProjectLayout, path: String, mut file: Script) {
    let index = project.files.len();
    let blocks = linked.blocks.len() as u32;
    let steps = linked.steps.len() as u32;
    let tags = linked.tags.len() as u32;
    let items = linked.items.len() as u32;
    let speakers = linked.speakers.len() as u32;
    let auto = linked.auto_policies.len() as u32;
    let block = |id: BlockId| BlockId(id.0 + blocks);
    let step = |id: StepId| StepId(id.0 + steps);
    let tag = |id: TagId| TagId(id.0 + tags);
    let item = |id: ItemId| ItemId(id.0 + items);
    let segments = |sequence: &mut Vec<TextSegment>| {
        for segment in sequence {
            if let TextSegment::Tag(id) = segment {
                *id = tag(*id);
            }
        }
    };

    let mut sections = SectionIndex::new(&Script {
        blocks: Vec::new(),
        ..Script::default()
    });
    for (i, node) in file.blocks.iter_mut().enumerate() {
        sections.insert(&node.label, block(BlockId(i as u32)));
        node.steps.iter_mut().for_each(|id| *id = step(*id));
    }
    for node in &mut file.steps {
        node.tags.iter_mut().for_each(|id| *id = tag(*id));
        node.lexical_auto_policy = node.lexical_auto_policy.map(|id| AutoId(id.0 + auto));
        match &mut node.kind {
            StepKind::Text {
                section,
                speaker_segments,
                text_variant_segments,
                ..
            } => {
                *section = section.map(block);
                segments(speaker_segments);
                text_variant_segments
                    .iter_mut()
                    .for_each(|(_, value)| segments(value));
            }
            StepKind::Conditional { branches } => {
                for branch in branches {
                    branch.tags.iter_mut().for_each(|id| *id = tag(*id));
                    branch.steps.iter_mut().for_each(|id| *id = step(*id));
                }
            }
            StepKind::Container {
                items, conditions, ..
            } => {
                items.iter_mut().for_each(|id| *id = item(*id));
                conditions.iter_mut().for_each(|id| *id = step(*id));
            }
            _ => {}
        }
    }
    for node in &mut file.items {
        node.id = format!("{path}:{}", node.id);
        node.section = node.section.map(block);
        node.target_jump = node.target_jump.map(step);
        node.tags.iter_mut().for_each(|id| *id = tag(*id));
        node.inline_steps.iter_mut().for_each(|id| *id = step(*id));
        node.label_variant_segments
            .iter_mut()
            .for_each(|(_, value)| segments(value));
    }
    for speaker in &mut file.speakers {
        speaker
            .default_tags
            .iter_mut()
            .for_each(|id| *id = tag(*id));
        speaker
            .display_name_segments
            .iter_mut()
            .for_each(|(_, value)| segments(value));
    }
    for policy in &mut file.auto_policies {
        policy.scope_block = block(policy.scope_block);
    }

    if index == 0 {
        linked.default_lang = file.default_lang.take();
        linked.has_explicit_default_lang = file.has_explicit_default_lang;
        linked.tag_check_disabled = file.tag_check_disabled;
    }
    linked.has_localization |= file.has_localization;
    project.file_by_path.insert(path.clone(), index);
    project.files.push(File {
        path,
        sections,
        root: block(BlockId(0)),
        speakers: file
            .speakers_by_alias
            .into_iter()
            .map(|(name, id)| (name, SpeakerId(id.0 + speakers)))
            .collect(),
    });
    project
        .block_files
        .extend(std::iter::repeat_n(index, file.blocks.len()));
    project
        .step_files
        .extend(std::iter::repeat_n(index, file.steps.len()));
    project
        .tag_files
        .extend(std::iter::repeat_n(index, file.tags.len()));
    linked.blocks.append(&mut file.blocks);
    linked.steps.append(&mut file.steps);
    linked.tags.append(&mut file.tags);
    linked.items.append(&mut file.items);
    linked.speakers.append(&mut file.speakers);
    linked.auto_policies.append(&mut file.auto_policies);
}

impl Script {
    #[inline(always)]
    pub(crate) fn project_layout(&self) -> Option<&ProjectLayout> {
        if cfg!(feature = "multi-file-projects") {
            self.project.as_ref()
        } else {
            None
        }
    }

    pub fn block_file_path(&self, block: BlockId) -> Option<&str> {
        self.project_layout()
            .map(|project| project.block_path(block))
    }

    pub fn step_file_path(&self, step: StepId) -> Option<&str> {
        self.project_layout().map(|project| project.step_path(step))
    }

    pub fn tag_file_path(&self, tag: TagId) -> Option<&str> {
        let project = self.project_layout()?;
        Some(&project.files[project.tag_files[tag.0 as usize]].path)
    }

    pub fn find_project_target(&self, origin: &str, target: &str) -> Option<BlockId> {
        self.project_layout()?.target(origin, target)
    }
}
