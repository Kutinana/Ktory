#![forbid(unsafe_code)]

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod ast;
#[cfg(feature = "compact-reader")]
mod decimal;
pub mod declarations;
mod diagnostic;
pub mod dotnet;
pub mod json;
mod linter;
mod locale;
mod parser;
mod project;
pub mod runtime;
mod sha256;
mod text;
mod validator;

pub use ast::{Script, SyntaxError};
#[cfg(feature = "project-lint")]
pub use declarations::{FileDiagnostic, MergeResult};
pub use declarations::{TagDeclarationParseResult, TagDeclarations};
pub use diagnostic::{DiagnosticAction, DiagnosticCode, DiagnosticParams};
pub use linter::{legacy_text_edits, lint};
#[cfg(feature = "incremental-lint")]
pub use linter::{IncrementalLint, LintUpdate};
pub use parser::{
    analyze, analyze_json, analyze_with_project, analyze_with_project_json, legacy_guard_edits,
    parse, script_errors,
};
pub use project::{
    normalize_project_path, ExternalSection, ProjectBundle, ProjectContext, ProjectTarget,
    SharedSpeaker,
};
pub use runtime::{DomainRevisions, LanePresentationMetadata, ResolvedTextSegment, Sequencer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Information = 3,
    Hint = 4,
}

/// A source replacement over an end-exclusive range, using one-based lines
/// and UTF-16 columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEdit {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub replacement: String,
    /// A behavior change to review when applying the replacement.
    pub notice: Option<&'static str>,
}

impl SourceEdit {
    pub fn dump(&self) -> json::Json {
        let mut fields = vec![
            ("line".into(), self.line.into()),
            ("column".into(), self.column.into()),
            ("endLine".into(), self.end_line.into()),
            ("endColumn".into(), self.end_column.into()),
            ("replacement".into(), self.replacement.as_str().into()),
        ];
        if let Some(notice) = self.notice {
            fields.push(("notice".into(), notice.into()));
        }
        json::Json::Object(fields)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub fix: Option<SourceEdit>,
}

impl Diagnostic {
    pub fn new(
        severity: Severity,
        code: impl Into<String>,
        message: impl Into<String>,
        line: u32,
        column: u32,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            message: message.into(),
            line,
            column,
            end_line: line,
            end_column: column,
            fix: None,
        }
    }

    pub fn with_end(mut self, end_line: u32, end_column: u32) -> Self {
        self.end_line = if end_line > 0 { end_line } else { self.line };
        self.end_column = if end_column > 0 {
            end_column
        } else {
            self.column
        };
        self
    }

    pub fn dump(&self) -> json::Json {
        use json::Json;
        let mut fields = vec![
            ("severity", Json::number(self.severity as u8)),
            ("code", self.code.clone().into()),
            ("message", self.message.clone().into()),
            ("line", self.line.into()),
            ("column", self.column.into()),
            ("endLine", self.end_line.into()),
            ("endColumn", self.end_column.into()),
        ];
        if let Some(fix) = &self.fix {
            fields.push(("fix", fix.dump()));
        }
        Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        )
    }

    pub fn with_fix(mut self, fix: SourceEdit) -> Self {
        self.fix = Some(fix);
        self
    }
}
