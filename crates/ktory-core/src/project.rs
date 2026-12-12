use std::collections::{HashMap, HashSet};

use crate::ast::{eq_ci, Script, Speaker, SpeakerId, StepKind, TagId, TextSegment};
use crate::dotnet::{ordinal_ignore_case_key, with_ordinal_ignore_case_key};
use crate::json::Json;
use crate::{DiagnosticAction, DiagnosticCode, DiagnosticParams, SyntaxError};

mod bundle;
pub(crate) use bundle::bundle_error;
pub use bundle::{normalize_project_path, ProjectBundle, ProjectLayout, ProjectTarget};

/// A named section declaration in another script. Lines start at one.
#[derive(Clone, Debug)]
pub struct ExternalSection {
    pub name: String,
    pub path: String,
    pub line: u32,
}

/// The original source of a single @speaker declaration, with its decorators.
#[derive(Clone, Debug)]
pub struct SharedSpeaker {
    pub source: String,
    pub path: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
enum ExternalMatch {
    Unique(ExternalSection),
    Ambiguous,
}

/// Symbols discovered by the host in other files. Core applies the same
/// declaration grammar and lookup rules to preview and read-only analysis.
#[derive(Clone, Debug, Default)]
pub struct ProjectContext {
    active: bool,
    sections: HashMap<String, ExternalMatch>,
    speakers: Vec<SharedSpeaker>,
    pub(crate) bundle_defaults: Option<Box<Script>>,
}

impl ProjectContext {
    pub fn new(sections: Vec<ExternalSection>, speakers: Vec<SharedSpeaker>) -> Self {
        let mut context = Self::default();
        context.set_external_sections(sections);
        context.set_shared_speakers(speakers);
        context
    }

    pub fn set_external_sections(&mut self, sections: Vec<ExternalSection>) {
        self.sections.clear();
        for section in sections {
            if !crate::parser::section_name(&section.name) || eq_ci(&section.name, "root") {
                continue;
            }
            self.sections
                .entry(ordinal_ignore_case_key(&section.name))
                .and_modify(|found| match found {
                    ExternalMatch::Unique(original)
                        if original.path == section.path && original.line == section.line => {}
                    _ => *found = ExternalMatch::Ambiguous,
                })
                .or_insert(ExternalMatch::Unique(section));
        }
    }

    pub fn set_shared_speakers(&mut self, speakers: Vec<SharedSpeaker>) {
        self.speakers = speakers;
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn is_empty(&self) -> bool {
        !self.active && self.sections.is_empty() && self.speakers.is_empty()
    }

    #[inline(always)]
    pub(crate) fn bundle_defaults(&self) -> Option<&Script> {
        if cfg!(feature = "multi-file-projects") {
            self.bundle_defaults.as_deref()
        } else {
            None
        }
    }

    pub(crate) fn for_bundle(defaults: &Script) -> Self {
        Self {
            bundle_defaults: Some(Box::new(defaults.clone())),
            ..Self::default()
        }
    }

    /// Parse the active script with project declarations in a separate scope.
    /// Uniquely resolved external transfers remain available for a host handoff.
    pub fn parse(&self, source: &str) -> Result<Script, SyntaxError> {
        crate::parser::parse_for_project_session(source, self).map(|(file, _)| file)
    }

    /// Called once the active file's own section index has failed to resolve
    /// a reference. A unique external target is a valid editor navigation.
    pub fn reference_diagnostic(
        &self,
        target: &str,
        action: DiagnosticAction,
        line: u32,
    ) -> Option<SyntaxError> {
        if self.sections.is_empty() {
            return None;
        }
        let found = with_ordinal_ignore_case_key(target, |key| self.sections.get(key))?;
        let mut params = DiagnosticParams {
            target: Some(target.into()),
            action: Some(action),
            ..DiagnosticParams::at(line)
        };
        let (code, message) = match found {
            ExternalMatch::Unique(section) => {
                params.path = Some(section.path.clone());
                params.related_line = Some(section.line);
                (
                    DiagnosticCode::ExternalSection,
                    format!("Section '{target}' is in '{}'.", section.path),
                )
            }
            ExternalMatch::Ambiguous => (
                DiagnosticCode::AmbiguousSection,
                format!("Section '{target}' has multiple project declarations."),
            ),
        };
        Some(SyntaxError::new(message, line, u32::from(line > 0)).with_details(code, params))
    }

    pub(crate) fn bind_shared_speakers(
        &self,
        file: &mut Script,
        mut symbols: Option<&mut Vec<Json>>,
    ) -> Vec<SyntaxError> {
        if let Some(defaults) = self.bundle_defaults() {
            let header = &mut file.blocks[0].declared_languages;
            let inherited = &defaults.blocks[0].declared_languages;
            header.default_language = header
                .default_language
                .take()
                .or_else(|| inherited.default_language.clone());
            header.primary_language = header
                .primary_language
                .take()
                .or_else(|| inherited.primary_language.clone());
            header.secondary_language = header
                .secondary_language
                .take()
                .or_else(|| inherited.secondary_language.clone());
            file.default_lang = header
                .default_language
                .clone()
                .or_else(|| file.default_lang.take());
            file.tag_check_disabled |= defaults.tag_check_disabled;
            let local_speakers = file.speakers.len();
            let locals = file.speakers_by_alias.clone();
            for speaker in &defaults.speakers {
                if speaker.aliases.iter().any(|alias| {
                    locals.iter().any(|(local, _)| local == alias)
                        || file
                            .speakers
                            .iter()
                            .take(local_speakers)
                            .any(|local| local.id.is_some() && local.id == speaker.id)
                }) {
                    continue;
                }
                let mut inherited = speaker.clone();
                let mut tags = Vec::new();
                for id in &mut inherited.default_tags {
                    tags.push(defaults[*id].clone());
                    *id = TagId(tags.len() as u32 - 1);
                }
                for (_, segments) in &mut inherited.display_name_segments {
                    for segment in segments {
                        if let TextSegment::Tag(id) = segment {
                            tags.push(defaults[*id].clone());
                            *id = TagId(tags.len() as u32 - 1);
                        }
                    }
                }
                import_speaker(file, inherited, tags);
            }
            return Vec::new();
        }
        if self.speakers.is_empty() {
            return Vec::new();
        }
        let mut origins = HashSet::new();
        let candidates: Vec<_> = self
            .speakers
            .iter()
            .filter(|candidate| origins.insert((&candidate.path, candidate.line)))
            .filter_map(|origin| {
                parse_shared_speaker(origin).map(|(speaker, tags)| (origin, speaker, tags))
            })
            .collect();
        let local: HashSet<_> = file
            .speakers_by_alias
            .iter()
            .map(|(alias, _)| alias.as_str())
            .collect();
        let mut aliases = HashMap::<&str, usize>::new();
        for (_, speaker, _) in &candidates {
            for alias in &speaker.aliases {
                *aliases.entry(alias).or_default() += 1;
            }
        }
        let accepted: Vec<_> = candidates
            .iter()
            .map(|(_, speaker, _)| {
                speaker
                    .aliases
                    .iter()
                    .all(|alias| !local.contains(alias.as_str()) && aliases[alias.as_str()] == 1)
            })
            .collect();
        let ambiguous: HashSet<_> = candidates
            .iter()
            .zip(&accepted)
            .filter(|(_, accepted)| !**accepted)
            .flat_map(|((_, speaker, _), _)| speaker.aliases.iter().map(String::as_str))
            .collect();
        let mut reported = HashSet::new();
        let mut errors = Vec::new();
        for step in &file.steps {
            let StepKind::Text {
                speaker: Some(alias),
                ..
            } = &step.kind
            else {
                continue;
            };
            if ambiguous.contains(alias.as_str())
                && !local.contains(alias.as_str())
                && reported.insert(alias)
            {
                errors.push(
                    SyntaxError::new(
                        format!("Speaker '{alias}' has conflicting project declarations."),
                        step.line_number,
                        step.source_column,
                    )
                    .with_details(
                        DiagnosticCode::AmbiguousSpeaker,
                        DiagnosticParams {
                            target: Some(alias.clone()),
                            ..DiagnosticParams::at(step.line_number)
                        },
                    ),
                );
            }
        }
        for ((origin, speaker, tags), accepted) in candidates.into_iter().zip(accepted) {
            if accepted {
                if let Some(symbols) = symbols.as_deref_mut() {
                    symbols.push(shared_symbol(origin, &speaker));
                }
                import_speaker(file, speaker, tags);
            }
        }
        errors
    }
}

fn shared_symbol(origin: &SharedSpeaker, speaker: &Speaker) -> Json {
    Json::object([
        ("path", origin.path.as_str().into()),
        ("line", origin.line.into()),
        ("id", speaker.id.as_deref().unwrap_or_default().into()),
        (
            "aliases",
            Json::Array(
                speaker
                    .aliases
                    .iter()
                    .map(|alias| alias.as_str().into())
                    .collect(),
            ),
        ),
        (
            "names",
            Json::Object(
                speaker
                    .display_names
                    .iter()
                    .map(|(lang, name)| (lang.clone(), name.as_str().into()))
                    .collect(),
            ),
        ),
    ])
}

fn parse_shared_speaker(candidate: &SharedSpeaker) -> Option<(Speaker, Vec<crate::ast::Tag>)> {
    let (mut file, _) = crate::parser::parse_with_index(&candidate.source).ok()?;
    if file.speakers.len() != 1 || !file.steps.is_empty() || file.blocks.len() != 1 {
        return None;
    }
    Some((file.speakers.pop()?, file.tags))
}

fn import_speaker(file: &mut Script, mut speaker: Speaker, mut tags: Vec<crate::ast::Tag>) {
    let offset = file.tags.len() as u32;
    for tag in &mut tags {
        tag.source_range = (0, 0, 0, 0);
    }
    file.tags.append(&mut tags);
    for tag in &mut speaker.default_tags {
        *tag = TagId(tag.0 + offset);
    }
    for (_, segments) in &mut speaker.display_name_segments {
        for segment in segments {
            if let TextSegment::Tag(id) = segment {
                *id = TagId(id.0 + offset);
            }
        }
    }
    let id = SpeakerId(file.speakers.len() as u32);
    file.speakers_by_alias
        .extend(speaker.aliases.iter().map(|alias| (alias.clone(), id)));
    // Imported declarations may belong to any file. Zero denotes a symbol
    // with no source line in this script and prevents misdirected warnings.
    speaker.line_number = 0;
    file.speakers.push(speaker);
    file.has_localization = true;
    file.default_lang.get_or_insert_with(|| "zh".into());
}
