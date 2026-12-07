#![forbid(unsafe_code)]

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod ast;
pub mod declarations;
pub mod dotnet;
pub mod json;
mod linter;
mod parser;
pub mod runtime;
mod sha256;
mod text;
mod validator;

pub use ast::{Script, SyntaxError};
pub use declarations::{FileDiagnostic, MergeResult, TagDeclarationParseResult, TagDeclarations};
pub use linter::{lint, IncrementalLint, LintUpdate};
pub use parser::parse;
pub use runtime::Sequencer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Information = 3,
    Hint = 4,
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
        Json::object([
            ("severity", Json::number(self.severity as u8)),
            ("code", self.code.clone().into()),
            ("message", self.message.clone().into()),
            ("line", self.line.into()),
            ("column", self.column.into()),
            ("endLine", self.end_line.into()),
            ("endColumn", self.end_column.into()),
        ])
    }
}
