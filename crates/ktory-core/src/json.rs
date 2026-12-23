use std::fmt;

/// Minimal JSON value used by the core's declaration reader and interchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    /// String containing UTF-16 code units that cannot be represented in UTF-8.
    Utf16String(Vec<u16>),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn object<const N: usize>(fields: [(&str, Json); N]) -> Self {
        Self::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    pub fn number(value: impl ToString) -> Self {
        Self::Number(value.to_string())
    }

    pub fn parse(text: &str) -> Result<Self, JsonError> {
        read(text).map(LocatedValue::into_json)
    }

    pub fn get(&self, key: &str) -> Option<&Self> {
        if let Self::Object(entries) = self {
            entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn as_array(&self) -> Option<&[Self]> {
        if let Self::Array(values) = self {
            Some(values)
        } else {
            None
        }
    }

    pub fn stringify(&self) -> String {
        self.stringify_with(quote)
    }

    pub(crate) fn stringify_with<F>(&self, quote: F) -> String
    where
        F: Copy + Fn(&mut String, &str),
    {
        let mut output = String::with_capacity(self.estimated_len());
        self.write(&mut output, quote);
        output
    }

    pub(crate) fn write_to(&self, output: &mut String) {
        self.write(output, quote);
    }

    #[cfg(not(feature = "compact-reader"))]
    pub(crate) fn estimated_len(&self) -> usize {
        self.estimated_len_at(1)
    }

    #[cfg(feature = "compact-reader")]
    pub(crate) fn estimated_len(&self) -> usize {
        0
    }

    #[cfg(not(feature = "compact-reader"))]
    fn estimated_len_at(&self, depth: u8) -> usize {
        match self {
            Self::Null => 4,
            Self::Bool(true) => 4,
            Self::Bool(false) => 5,
            Self::Number(text) => text.len(),
            Self::String(text) => text.len() + 2,
            Self::Utf16String(units) => units.len() + 2,
            Self::Array(values) => {
                if depth == 0 {
                    2 + values.len() * 44
                } else {
                    2 + values.len().saturating_sub(1)
                        + values
                            .iter()
                            .map(|value| value.estimated_len_at(depth - 1))
                            .sum::<usize>()
                }
            }
            Self::Object(entries) => {
                if depth == 0 {
                    2 + entries.len() * 20
                } else {
                    2 + entries.len().saturating_sub(1)
                        + entries
                            .iter()
                            .map(|(k, v)| k.len() + 3 + v.estimated_len_at(depth - 1))
                            .sum::<usize>()
                }
            }
        }
    }

    fn write<F>(&self, output: &mut String, quote: F)
    where
        F: Copy + Fn(&mut String, &str),
    {
        match self {
            Self::Null => output.push_str("null"),
            Self::Bool(flag) => output.push_str(if *flag { "true" } else { "false" }),
            Self::Number(text) => output.push_str(text),
            Self::String(text) => quote(output, text),
            Self::Utf16String(units) => quote_utf16(output, units.iter().copied()),
            Self::Array(values) => {
                output.push('[');
                for (i, value) in values.iter().enumerate() {
                    if i != 0 {
                        output.push(',');
                    }
                    value.write(output, quote);
                }
                output.push(']');
            }
            Self::Object(entries) => {
                output.push('{');
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i != 0 {
                        output.push(',');
                    }
                    quote(output, key);
                    output.push(':');
                    value.write(output, quote);
                }
                output.push('}');
            }
        }
    }
}

fn push_escaped_unit(output: &mut String, unit: u16) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let buf = [
        b'\\',
        b'u',
        HEX[((unit >> 12) & 15) as usize],
        HEX[((unit >> 8) & 15) as usize],
        HEX[((unit >> 4) & 15) as usize],
        HEX[(unit & 15) as usize],
    ];
    output.push_str(std::str::from_utf8(&buf).expect("ASCII hex escape"));
}

pub(crate) fn quote_utf16(output: &mut String, units: impl IntoIterator<Item = u16>) {
    output.push('"');
    for unit in units {
        match unit {
            34 => output.push_str("\\\""),
            92 => output.push_str("\\\\"),
            0..=31 | 0xd800..=0xdfff => push_escaped_unit(output, unit),
            _ => output.push(char::from_u32(u32::from(unit)).expect("BMP non-surrogate")),
        }
    }
    output.push('"');
}

const ESCAPE_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 0x20 {
        table[i] = 1;
        i += 1;
    }
    table[b'"' as usize] = b'"';
    table[b'\\' as usize] = b'\\';
    table[0x08] = b'b';
    table[0x0c] = b'f';
    table[b'\n' as usize] = b'n';
    table[b'\r' as usize] = b'r';
    table[b'\t' as usize] = b't';
    table
};

#[cfg_attr(not(feature = "compact-reader"), inline)]
#[cfg_attr(feature = "compact-reader", inline(never))]
pub(crate) fn quote(output: &mut String, text: &str) {
    output.push('"');
    let mut start = 0;
    for (index, &byte) in text.as_bytes().iter().enumerate() {
        let esc = ESCAPE_TABLE[byte as usize];
        if esc == 0 {
            continue;
        }
        if start < index {
            output.push_str(&text[start..index]);
        }
        match esc {
            b'"' => output.push_str("\\\""),
            b'\\' => output.push_str("\\\\"),
            b'b' => output.push_str("\\b"),
            b'f' => output.push_str("\\f"),
            b'n' => output.push_str("\\n"),
            b'r' => output.push_str("\\r"),
            b't' => output.push_str("\\t"),
            _ => push_escaped_unit(output, u16::from(byte)),
        }
        start = index + 1;
    }
    if start < text.len() {
        output.push_str(&text[start..]);
    }
    output.push('"');
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

macro_rules! from_number {
    ($($type:ty),*) => {$(
        impl From<$type> for Json {
            fn from(value: $type) -> Self {
                Self::number(value)
            }
        }
    )*};
}

from_number!(u32, i32, usize, i64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonError {
    pub position: Position,
    pub message: String,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (Line: {}, Column: {})",
            self.message, self.position.line, self.position.column
        )
    }
}

impl std::error::Error for JsonError {}

// Keep each property's original location and duplicate keys, as in the C# reader.
#[derive(Debug)]
pub(crate) struct LocatedValue {
    pub position: Position,
    pub data: LocatedData,
}

#[derive(Debug)]
pub(crate) enum LocatedData {
    Null,
    Bool(bool),
    Number(String),
    String(String, #[cfg(feature = "snapshots")] Option<Box<[u16]>>),
    Array(Vec<LocatedValue>),
    Object(Vec<Property>),
}

#[derive(Debug)]
pub(crate) struct Property {
    pub name: String,
    #[cfg(feature = "snapshots")]
    pub unpaired_name: Option<Box<[u16]>>,
    pub position: Position,
    pub value: LocatedValue,
}

impl LocatedValue {
    fn into_json(self) -> Json {
        match self.data {
            LocatedData::Null => Json::Null,
            LocatedData::Bool(flag) => Json::Bool(flag),
            LocatedData::Number(text) => Json::Number(text),
            LocatedData::String(text, ..) => Json::String(text),
            LocatedData::Array(values) => {
                Json::Array(values.into_iter().map(Self::into_json).collect())
            }
            LocatedData::Object(entries) => Json::Object(
                entries
                    .into_iter()
                    .map(|p| (p.name, p.value.into_json()))
                    .collect(),
            ),
        }
    }
}

pub(crate) fn read(text: &str) -> Result<LocatedValue, JsonError> {
    // The C# scanner indexes UTF-16 directly. Using the same unit ensures positions
    // count both code units of a supplementary character.
    let mut reader = Reader {
        text: text.encode_utf16().collect(),
        offset: 0,
        line: 1,
        line_start: 0,
    };
    let value = reader.read_value(0)?;
    reader.skip_whitespace();
    if reader.offset != reader.text.len() {
        return Err(reader.error("Remove extra content after the JSON value."));
    }
    Ok(value)
}

struct Reader {
    text: Vec<u16>,
    offset: usize,
    line: u32,
    line_start: usize,
}

struct ParsedString {
    text: String,
    #[cfg(feature = "snapshots")]
    unpaired: Option<Box<[u16]>>,
}

impl Reader {
    fn current(&self) -> u16 {
        self.text.get(self.offset).copied().unwrap_or(0)
    }

    fn location(&self) -> Position {
        Position {
            line: self.line,
            column: (self.offset - self.line_start + 1) as u32,
        }
    }

    fn error(&self, message: impl Into<String>) -> JsonError {
        JsonError {
            position: self.location(),
            message: message.into(),
        }
    }

    fn consume(&mut self, c: u8) -> bool {
        if self.current() != u16::from(c) {
            return false;
        }
        self.offset += 1;
        true
    }

    fn skip_whitespace(&mut self) {
        loop {
            if self.consume(b' ') || self.consume(b'\t') {
                continue;
            }
            if self.consume(b'\r') {
                self.consume(b'\n');
            } else if !self.consume(b'\n') {
                return;
            }
            self.line += 1;
            self.line_start = self.offset;
        }
    }

    fn read_value(&mut self, depth: u32) -> Result<LocatedValue, JsonError> {
        self.skip_whitespace();
        if depth > 32 {
            return Err(self.error("Reduce the nesting depth of the JSON value."));
        }
        let position = self.location();
        let data = match self.current() {
            123 => LocatedData::Object(self.read_object(depth)?),
            91 => LocatedData::Array(self.read_array(depth)?),
            34 => {
                let value = self.read_string()?;
                LocatedData::String(
                    value.text,
                    #[cfg(feature = "snapshots")]
                    value.unpaired,
                )
            }
            116 => {
                self.read_literal("true")?;
                LocatedData::Bool(true)
            }
            102 => {
                self.read_literal("false")?;
                LocatedData::Bool(false)
            }
            110 => {
                self.read_literal("null")?;
                LocatedData::Null
            }
            c if c == 45 || is_digit(c) => {
                let start = self.offset;
                self.read_number()?;
                LocatedData::Number(String::from_utf16_lossy(&self.text[start..self.offset]))
            }
            _ => return Err(self.error("Expected a JSON value.")),
        };
        Ok(LocatedValue { position, data })
    }

    fn read_object(&mut self, depth: u32) -> Result<Vec<Property>, JsonError> {
        self.offset += 1;
        let mut properties = Vec::new();
        self.skip_whitespace();
        if self.consume(b'}') {
            return Ok(properties);
        }
        loop {
            self.skip_whitespace();
            let position = self.location();
            let ParsedString {
                text: name,
                #[cfg(feature = "snapshots")]
                    unpaired: unpaired_name,
            } = self.read_string()?;
            self.skip_whitespace();
            if !self.consume(b':') {
                return Err(self.error("Expected ':' after the JSON property name."));
            }
            let value = self.read_value(depth + 1)?;
            properties.push(Property {
                name,
                #[cfg(feature = "snapshots")]
                unpaired_name,
                position,
                value,
            });
            self.skip_whitespace();
            if self.consume(b'}') {
                return Ok(properties);
            }
            if !self.consume(b',') {
                return Err(
                    self.error("Expected ',' between JSON properties or '}' to close the object.")
                );
            }
        }
    }

    fn read_array(&mut self, depth: u32) -> Result<Vec<LocatedValue>, JsonError> {
        self.offset += 1;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.consume(b']') {
            return Ok(items);
        }
        loop {
            items.push(self.read_value(depth + 1)?);
            self.skip_whitespace();
            if self.consume(b']') {
                return Ok(items);
            }
            if !self.consume(b',') {
                return Err(
                    self.error("Expected ',' between JSON items or ']' to close the array.")
                );
            }
        }
    }

    fn read_string(&mut self) -> Result<ParsedString, JsonError> {
        if !self.consume(b'"') {
            return Err(self.error("Expected a double-quoted JSON string."));
        }
        let mut text = Vec::new();
        while self.offset < self.text.len() {
            let c = self.current();
            if self.consume(b'"') {
                return Ok(match String::from_utf16(&text) {
                    Ok(text) => ParsedString {
                        text,
                        #[cfg(feature = "snapshots")]
                        unpaired: None,
                    },
                    Err(_) => ParsedString {
                        text: String::from_utf16_lossy(&text),
                        #[cfg(feature = "snapshots")]
                        unpaired: Some(text.into()),
                    },
                });
            }
            if c < 32 {
                return Err(self.error("Escape control characters inside JSON strings."));
            }
            self.offset += 1;
            if c != 92 {
                text.push(c);
                continue;
            }
            let escaped = match self.current() {
                34 => 34,
                92 => 92,
                47 => 47,
                98 => 8,
                102 => 12,
                110 => 10,
                114 => 13,
                116 => 9,
                117 => {
                    self.offset += 1;
                    text.push(self.read_unicode_escape()?);
                    continue;
                }
                _ => return Err(self.error("Use a valid JSON escape sequence after '\\'.")),
            };
            text.push(escaped);
            self.offset += 1;
        }
        Err(self.error("Close the JSON string with a double quote."))
    }

    fn read_unicode_escape(&mut self) -> Result<u16, JsonError> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = match self.current() {
                c @ 48..=57 => c - 48,
                c @ 97..=102 => c - 97 + 10,
                c @ 65..=70 => c - 65 + 10,
                _ => return Err(self.error("Use four hexadecimal digits after '\\u'.")),
            };
            value = value * 16 + digit;
            self.offset += 1;
        }
        Ok(value)
    }

    fn read_number(&mut self) -> Result<(), JsonError> {
        self.consume(b'-');
        if !self.consume(b'0') {
            self.read_digits()?;
        }
        if self.consume(b'.') {
            self.read_digits()?;
        }
        if self.consume(b'e') || self.consume(b'E') {
            if !self.consume(b'+') {
                self.consume(b'-');
            }
            self.read_digits()?;
        }
        Ok(())
    }

    fn read_digits(&mut self) -> Result<(), JsonError> {
        if !is_digit(self.current()) {
            return Err(self.error("Expected a digit in the JSON number."));
        }
        while is_digit(self.current()) {
            self.offset += 1;
        }
        Ok(())
    }

    fn read_literal(&mut self, literal: &str) -> Result<(), JsonError> {
        for c in literal.bytes() {
            if !self.consume(c) {
                return Err(self.error(format!("Write '{literal}' in full.")));
            }
        }
        Ok(())
    }
}

fn is_digit(c: u16) -> bool {
    (48..=57).contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_locations_are_utf16_and_include_lone_cr() {
        let error = Json::parse("{\r\n\"😀\":0,\r\"中文\u{301}\"!}").unwrap_err();
        assert_eq!(error.position, Position { line: 3, column: 6 });
        let error = Json::parse("{\"😀\"!}").unwrap_err();
        assert_eq!(error.position.column, 6);
    }

    #[test]
    fn maintains_duplicate_entries_and_decodes_surrogates() {
        let text = r#"{"😀":"\uD83D\uDE00","😀":0e-2}"#;
        let parsed = Json::parse(text).unwrap();
        assert_eq!(parsed.stringify(), r#"{"😀":"😀","😀":0e-2}"#);
    }

    #[test]
    fn quote_escapes_control_characters_and_preserves_multibyte_utf8_runs() {
        let mut input = String::from("plain 日本語 😀 \"quoted\" \\slash\\ ");
        for code in 0u8..0x20 {
            input.push(char::from(code));
        }
        input.push_str(" trailing 中文✨");

        let mut actual = String::new();
        quote(&mut actual, &input);

        let mut expected = String::from("\"plain 日本語 😀 \\\"quoted\\\" \\\\slash\\\\ ");
        for code in 0u8..0x20 {
            match code {
                0x08 => expected.push_str("\\b"),
                0x09 => expected.push_str("\\t"),
                0x0a => expected.push_str("\\n"),
                0x0c => expected.push_str("\\f"),
                0x0d => expected.push_str("\\r"),
                _ => expected.push_str(&format!("\\u{code:04x}")),
            }
        }
        expected.push_str(" trailing 中文✨\"");

        assert_eq!(actual, expected);
        assert_eq!(Json::parse(&actual).unwrap(), Json::String(input));
    }
}
