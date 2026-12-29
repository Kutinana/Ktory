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
        match parse(text, false)? {
            ParsedValue::Json(value) => Ok(value),
            ParsedValue::Located(_) => unreachable!(),
        }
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
    Number(#[cfg(feature = "snapshots")] String),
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

pub(crate) fn read(text: &str) -> Result<LocatedValue, JsonError> {
    match parse(text, true)? {
        ParsedValue::Located(value) => Ok(value),
        ParsedValue::Json(_) => unreachable!(),
    }
}

enum ParsedValue {
    Json(Json),
    Located(LocatedValue),
}

impl ParsedValue {
    fn into_json(self) -> Json {
        match self {
            Self::Json(value) => value,
            Self::Located(_) => unreachable!(),
        }
    }

    fn into_located(self) -> LocatedValue {
        match self {
            Self::Located(value) => value,
            Self::Json(_) => unreachable!(),
        }
    }
}

fn parse(text: &str, located: bool) -> Result<ParsedValue, JsonError> {
    let mut reader = Reader {
        text,
        offset: 0,
        line: 1,
        column_offset: 0,
        column_utf16: 1,
        located,
    };
    let value = reader.read_value(0)?;
    reader.skip_whitespace();
    if reader.offset != reader.bytes().len() {
        return Err(reader.error("Remove extra content after the JSON value."));
    }
    Ok(value)
}

struct Reader<'a> {
    text: &'a str,
    offset: usize,
    line: u32,
    column_offset: usize,
    column_utf16: u32,
    located: bool,
}

struct ParsedString {
    text: String,
    #[cfg(feature = "snapshots")]
    unpaired: Option<Box<[u16]>>,
}

impl<'a> Reader<'a> {
    fn bytes(&self) -> &'a [u8] {
        self.text.as_bytes()
    }

    fn current(&self) -> u8 {
        self.bytes().get(self.offset).copied().unwrap_or(0)
    }

    fn location(&mut self) -> Position {
        // The C# scanner indexes UTF-16 directly. Advance incrementally from
        // the last measured byte on this line so supplementary scalars count as
        // two code units while keeping located parsing O(N) on minified inputs.
        if self.column_offset < self.offset {
            self.column_utf16 += utf16_len(&self.bytes()[self.column_offset..self.offset]);
            self.column_offset = self.offset;
        }
        Position {
            line: self.line,
            column: self.column_utf16,
        }
    }

    fn error(&mut self, message: impl Into<String>) -> JsonError {
        JsonError {
            position: self.location(),
            message: message.into(),
        }
    }

    fn consume(&mut self, c: u8) -> bool {
        if self.current() != c {
            return false;
        }
        self.offset += 1;
        true
    }

    fn skip_whitespace(&mut self) {
        let bytes = self.bytes();
        while self.offset < bytes.len() {
            match bytes[self.offset] {
                b' ' | b'\t' => self.offset += 1,
                b'\r' => {
                    self.offset += 1;
                    if self.current() == b'\n' {
                        self.offset += 1;
                    }
                    self.line += 1;
                    self.column_offset = self.offset;
                    self.column_utf16 = 1;
                }
                b'\n' => {
                    self.offset += 1;
                    self.line += 1;
                    self.column_offset = self.offset;
                    self.column_utf16 = 1;
                }
                _ => break,
            }
        }
    }

    fn read_value(&mut self, depth: u32) -> Result<ParsedValue, JsonError> {
        self.skip_whitespace();
        if depth > 32 {
            return Err(self.error("Reduce the nesting depth of the JSON value."));
        }
        let position = if self.located {
            self.location()
        } else {
            Position { line: 0, column: 0 }
        };
        match self.current() {
            b'{' => self.read_object(depth, position),
            b'[' => self.read_array(depth, position),
            b'"' => {
                let value = self.read_string()?;
                Ok(if self.located {
                    ParsedValue::Located(LocatedValue {
                        position,
                        data: LocatedData::String(
                            value.text,
                            #[cfg(feature = "snapshots")]
                            value.unpaired,
                        ),
                    })
                } else {
                    ParsedValue::Json(Json::String(value.text))
                })
            }
            b't' => {
                self.read_literal("true")?;
                Ok(if self.located {
                    ParsedValue::Located(LocatedValue {
                        position,
                        data: LocatedData::Bool(true),
                    })
                } else {
                    ParsedValue::Json(Json::Bool(true))
                })
            }
            b'f' => {
                self.read_literal("false")?;
                Ok(if self.located {
                    ParsedValue::Located(LocatedValue {
                        position,
                        data: LocatedData::Bool(false),
                    })
                } else {
                    ParsedValue::Json(Json::Bool(false))
                })
            }
            b'n' => {
                self.read_literal("null")?;
                Ok(if self.located {
                    ParsedValue::Located(LocatedValue {
                        position,
                        data: LocatedData::Null,
                    })
                } else {
                    ParsedValue::Json(Json::Null)
                })
            }
            b'-' | b'0'..=b'9' => {
                let text = self.read_number_slice()?;
                Ok(if self.located {
                    ParsedValue::Located(LocatedValue {
                        position,
                        data: LocatedData::Number(
                            #[cfg(feature = "snapshots")]
                            text.to_owned(),
                        ),
                    })
                } else {
                    ParsedValue::Json(Json::Number(text.to_owned()))
                })
            }
            _ => Err(self.error("Expected a JSON value.")),
        }
    }

    fn read_object(&mut self, depth: u32, object_pos: Position) -> Result<ParsedValue, JsonError> {
        self.offset += 1;
        let mut located_props = Vec::new();
        let mut json_props = Vec::new();
        self.skip_whitespace();
        if !self.consume(b'}') {
            loop {
                self.skip_whitespace();
                let position = if self.located {
                    self.location()
                } else {
                    Position { line: 0, column: 0 }
                };
                let name = self.read_string()?;
                self.skip_whitespace();
                if !self.consume(b':') {
                    return Err(self.error("Expected ':' after the JSON property name."));
                }
                let value = self.read_value(depth + 1)?;
                if self.located {
                    located_props.push(Property {
                        name: name.text,
                        #[cfg(feature = "snapshots")]
                        unpaired_name: name.unpaired,
                        position,
                        value: value.into_located(),
                    });
                } else {
                    json_props.push((name.text, value.into_json()));
                }
                self.skip_whitespace();
                if self.consume(b'}') {
                    break;
                }
                if !self.consume(b',') {
                    return Err(self.error(
                        "Expected ',' between JSON properties or '}' to close the object.",
                    ));
                }
            }
        }
        Ok(if self.located {
            ParsedValue::Located(LocatedValue {
                position: object_pos,
                data: LocatedData::Object(located_props),
            })
        } else {
            ParsedValue::Json(Json::Object(json_props))
        })
    }

    fn read_array(&mut self, depth: u32, array_pos: Position) -> Result<ParsedValue, JsonError> {
        self.offset += 1;
        let mut located_items = Vec::new();
        let mut json_items = Vec::new();
        self.skip_whitespace();
        if !self.consume(b']') {
            loop {
                let value = self.read_value(depth + 1)?;
                if self.located {
                    located_items.push(value.into_located());
                } else {
                    json_items.push(value.into_json());
                }
                self.skip_whitespace();
                if self.consume(b']') {
                    break;
                }
                if !self.consume(b',') {
                    return Err(
                        self.error("Expected ',' between JSON items or ']' to close the array.")
                    );
                }
            }
        }
        Ok(if self.located {
            ParsedValue::Located(LocatedValue {
                position: array_pos,
                data: LocatedData::Array(located_items),
            })
        } else {
            ParsedValue::Json(Json::Array(json_items))
        })
    }

    fn read_string(&mut self) -> Result<ParsedString, JsonError> {
        if !self.consume(b'"') {
            return Err(self.error("Expected a double-quoted JSON string."));
        }
        let start = self.offset;
        let mut run_start = start;
        let mut text = String::new();
        #[cfg(feature = "snapshots")]
        let mut unpaired: Option<Vec<u16>> = None;

        while self.offset < self.bytes().len() {
            let b = self.bytes()[self.offset];
            if b >= 32 && b != b'"' && b != b'\\' {
                self.offset += 1;
                continue;
            }
            let chunk = &self.text[run_start..self.offset];
            if b == b'"' {
                self.offset += 1;
                if run_start == start {
                    text = chunk.to_owned();
                } else {
                    text.push_str(chunk);
                    #[cfg(feature = "snapshots")]
                    if let Some(units) = &mut unpaired {
                        units.extend(chunk.encode_utf16());
                    }
                }
                return Ok(ParsedString {
                    text,
                    #[cfg(feature = "snapshots")]
                    unpaired: unpaired.map(Vec::into_boxed_slice),
                });
            }
            if b < 32 {
                return Err(self.error("Escape control characters inside JSON strings."));
            }
            text.push_str(chunk);
            #[cfg(feature = "snapshots")]
            if let Some(units) = &mut unpaired {
                units.extend(chunk.encode_utf16());
            }
            self.offset += 1;
            let escaped = match self.current() {
                b'"' => '"',
                b'\\' => '\\',
                b'/' => '/',
                b'b' => '\x08',
                b'f' => '\x0c',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => {
                    self.offset += 1;
                    let mut unit = self.read_unicode_escape()?;
                    loop {
                        if (0xd800..=0xdbff).contains(&unit)
                            && self.bytes().get(self.offset..self.offset + 2) == Some(b"\\u")
                        {
                            self.offset += 2;
                            let next = self.read_unicode_escape()?;
                            if (0xdc00..=0xdfff).contains(&next) {
                                let code = 0x10000
                                    + ((u32::from(unit - 0xd800) << 10) | u32::from(next - 0xdc00));
                                text.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                                #[cfg(feature = "snapshots")]
                                if let Some(units) = &mut unpaired {
                                    units.push(unit);
                                    units.push(next);
                                }
                                break;
                            }
                            #[cfg(feature = "snapshots")]
                            if self.located {
                                unpaired
                                    .get_or_insert_with(|| text.encode_utf16().collect())
                                    .push(unit);
                            }
                            text.push('\u{fffd}');
                            unit = next;
                            continue;
                        }
                        if let Some(ch) = char::from_u32(u32::from(unit)) {
                            text.push(ch);
                            #[cfg(feature = "snapshots")]
                            if let Some(units) = &mut unpaired {
                                units.push(unit);
                            }
                        } else {
                            #[cfg(feature = "snapshots")]
                            if self.located {
                                unpaired
                                    .get_or_insert_with(|| text.encode_utf16().collect())
                                    .push(unit);
                            }
                            text.push('\u{fffd}');
                        }
                        break;
                    }
                    run_start = self.offset;
                    continue;
                }
                _ => return Err(self.error("Use a valid JSON escape sequence after '\\'.")),
            };
            text.push(escaped);
            #[cfg(feature = "snapshots")]
            if let Some(units) = &mut unpaired {
                units.push(escaped as u16);
            }
            self.offset += 1;
            run_start = self.offset;
        }
        Err(self.error("Close the JSON string with a double quote."))
    }

    fn read_unicode_escape(&mut self) -> Result<u16, JsonError> {
        let mut value = 0u16;
        for _ in 0..4 {
            let digit = match self.current() {
                c @ b'0'..=b'9' => u16::from(c - b'0'),
                c @ b'a'..=b'f' => u16::from(c - b'a' + 10),
                c @ b'A'..=b'F' => u16::from(c - b'A' + 10),
                _ => return Err(self.error("Use four hexadecimal digits after '\\u'.")),
            };
            value = value * 16 + digit;
            self.offset += 1;
        }
        Ok(value)
    }

    fn read_number_slice(&mut self) -> Result<&'a str, JsonError> {
        let start = self.offset;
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
        Ok(&self.text[start..self.offset])
    }

    fn read_digits(&mut self) -> Result<(), JsonError> {
        if !self.current().is_ascii_digit() {
            return Err(self.error("Expected a digit in the JSON number."));
        }
        while self.current().is_ascii_digit() {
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

fn utf16_len(bytes: &[u8]) -> u32 {
    let mut units = 0u32;
    for &b in bytes {
        if (b & 0xc0) != 0x80 {
            units += 1 + u32::from(b >= 0xf0);
        }
    }
    units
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

    #[test]
    fn located_node_and_error_positions_track_utf16_across_line_endings() {
        let input =
            "{\r\n  \"a\": 1,\r  \"中文\": \"😀\",\n  \"😀\": [true, false, null, -12.5e+2]\r\n}";
        let root = read(input).unwrap();
        assert_eq!(root.position, Position { line: 1, column: 1 });
        let LocatedData::Object(props) = root.data else {
            panic!("expected object");
        };
        assert_eq!(props.len(), 3);
        // Line 2: `  "a": 1,`
        assert_eq!(props[0].name, "a");
        assert_eq!(props[0].position, Position { line: 2, column: 3 });
        assert_eq!(props[0].value.position, Position { line: 2, column: 8 });
        // Line 3 (after lone \r): `  "中文": "😀",`
        assert_eq!(props[1].name, "中文");
        assert_eq!(props[1].position, Position { line: 3, column: 3 });
        assert_eq!(props[1].value.position, Position { line: 3, column: 9 });
        // Line 4 (after \n): `  "😀": [true, false, null, -12.5e+2]`
        // `  ` (2) + `"` (1) + `😀` (2 UTF-16 units) + `": ` (3) -> `[` at col 9
        assert_eq!(props[2].name, "😀");
        assert_eq!(props[2].position, Position { line: 4, column: 3 });
        assert_eq!(props[2].value.position, Position { line: 4, column: 9 });
        let LocatedData::Array(items) = &props[2].value.data else {
            panic!("expected array");
        };
        assert_eq!(
            items[0].position,
            Position {
                line: 4,
                column: 10
            }
        );
        assert_eq!(
            items[1].position,
            Position {
                line: 4,
                column: 16
            }
        );
        assert_eq!(
            items[2].position,
            Position {
                line: 4,
                column: 23
            }
        );
        assert_eq!(
            items[3].position,
            Position {
                line: 4,
                column: 29
            }
        );

        // Error positions match between Json::parse and json::read on single-line and multi-line inputs
        for (bad, expected_pos) in [
            (
                "{\"😀\": \"\\u123Z\"}",
                Position {
                    line: 1,
                    column: 14,
                },
            ),
            ("{\r\"a😀b\"\n  !}", Position { line: 3, column: 3 }),
            (
                "[\"😀\", \"中文\"!]",
                Position {
                    line: 1,
                    column: 12,
                },
            ),
            (
                "{\"a\": \"😀\n\"}",
                Position {
                    line: 1,
                    column: 10,
                },
            ),
            ("true trailing", Position { line: 1, column: 6 }),
        ] {
            let err_json = Json::parse(bad).unwrap_err();
            let err_read = read(bad).unwrap_err();
            assert_eq!(err_json.position, expected_pos, "input: {bad:?}");
            assert_eq!(err_read, err_json, "input: {bad:?}");
        }
    }

    #[test]
    fn decodes_valid_surrogate_pairs_and_unpaired_surrogates() {
        // Valid surrogate pair
        assert_eq!(
            Json::parse(r#""\uD83D\uDE00""#).unwrap(),
            Json::String("😀".into())
        );

        // Consecutive high surrogates where the second pairs with a low surrogate
        assert_eq!(
            Json::parse(r#""\uD800\uD83D\uDE00""#).unwrap(),
            Json::String("\u{FFFD}😀".into())
        );

        // Lone high surrogate followed by BMP escape, literal text, and lone low surrogate
        assert_eq!(
            Json::parse(r#""A\uD800\u0042\n\uDC00😀""#).unwrap(),
            Json::String("A\u{FFFD}B\n\u{FFFD}😀".into())
        );

        #[cfg(feature = "snapshots")]
        {
            let valid = read(r#""\uD83D\uDE00""#).unwrap();
            let LocatedData::String(text, unpaired) = valid.data else {
                panic!("expected string");
            };
            assert_eq!(text, "😀");
            assert_eq!(unpaired, None);

            let replacement = read(r#""\uFFFD""#).unwrap();
            let LocatedData::String(text, unpaired) = replacement.data else {
                panic!("expected string");
            };
            assert_eq!(text, "\u{FFFD}");
            assert_eq!(unpaired, None);

            let consecutive = read(r#""😀\uD800\uD83D\uDE00\n\uDC00""#).unwrap();
            let LocatedData::String(text, unpaired) = consecutive.data else {
                panic!("expected string");
            };
            assert_eq!(text, "😀\u{FFFD}😀\n\u{FFFD}");
            assert_eq!(
                unpaired.as_deref(),
                Some(&[0xd83d, 0xde00, 0xd800, 0xd83d, 0xde00, 0x000a, 0xdc00][..])
            );
        }
    }

    #[test]
    fn enforces_nesting_depth_limit_of_32() {
        let ok_depth = format!("{}{}", "[".repeat(33), "]".repeat(33));
        assert!(Json::parse(&ok_depth).is_ok());
        assert!(read(&ok_depth).is_ok());

        let too_deep = format!("{}{}", "[".repeat(34), "]".repeat(34));
        let err_json = Json::parse(&too_deep).unwrap_err();
        let err_read = read(&too_deep).unwrap_err();
        assert_eq!(
            err_json.message,
            "Reduce the nesting depth of the JSON value."
        );
        assert_eq!(
            err_json.position,
            Position {
                line: 1,
                column: 34
            }
        );
        assert_eq!(err_read, err_json);
    }
}
