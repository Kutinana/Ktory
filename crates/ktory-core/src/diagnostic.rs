use crate::json::Json;

/// Stable codes used by editor integrations independently of the fallback text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticCode {
    MissingSection,
    ExternalSection,
    AmbiguousSection,
    AmbiguousSpeaker,
    UndeclaredSpeaker,
    UnreachableSection,
    DuplicateSection,
    InvalidSectionName,
    SyntaxError,
    RuntimeError,
    RequestError,
}

impl DiagnosticCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingSection => "missing_section",
            Self::ExternalSection => "external_section",
            Self::AmbiguousSection => "ambiguous_section",
            Self::AmbiguousSpeaker => "ambiguous_speaker",
            Self::UndeclaredSpeaker => "undeclared_speaker",
            Self::UnreachableSection => "unreachable_section",
            Self::DuplicateSection => "duplicate_section",
            Self::InvalidSectionName => "invalid_section_name",
            Self::SyntaxError => "syntax_error",
            Self::RuntimeError => "runtime_error",
            Self::RequestError => "request_error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticAction {
    Jump,
    Call,
    Track,
    Entry,
    Reserved,
}

impl DiagnosticAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jump => "jump",
            Self::Call => "call",
            Self::Track => "track",
            Self::Entry => "entry",
            Self::Reserved => "reserved",
        }
    }
}

/// Optional data for a diagnostic's localized message and source identity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticParams {
    pub target: Option<String>,
    pub action: Option<DiagnosticAction>,
    pub line: Option<u32>,
    pub related_line: Option<u32>,
    pub path: Option<String>,
    pub count: Option<u32>,
}

impl DiagnosticParams {
    pub fn at(line: u32) -> Self {
        Self {
            line: (line > 0).then_some(line),
            ..Self::default()
        }
    }

    pub fn dump(&self) -> Json {
        let mut fields = Vec::new();
        if let Some(target) = &self.target {
            fields.push(("target".into(), target.as_str().into()));
        }
        if let Some(action) = self.action {
            fields.push(("action".into(), action.as_str().into()));
        }
        if let Some(line) = self.line {
            fields.push(("line".into(), line.into()));
        }
        if let Some(line) = self.related_line {
            fields.push(("relatedLine".into(), line.into()));
        }
        if let Some(path) = &self.path {
            fields.push(("path".into(), path.as_str().into()));
        }
        if let Some(count) = self.count {
            fields.push(("count".into(), count.into()));
        }
        Json::Object(fields)
    }
}
