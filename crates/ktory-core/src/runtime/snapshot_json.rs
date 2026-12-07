use std::collections::HashSet;
use std::fmt;

use crate::{
    dotnet,
    json::{self, Json, LocatedData, LocatedValue},
};

use super::RuntimeError;

pub(super) const LONG_MAX: i64 = i64::MAX - 1;

pub(super) fn read(text: &str) -> Result<LocatedValue, RuntimeError> {
    if text.trim().is_empty() {
        return Err(RuntimeError::snapshot("The session snapshot is empty."));
    }
    json::read(text).map_err(|error| {
        RuntimeError::snapshot(format!(
            "Invalid session snapshot JSON at {}:{}. {}",
            error.position.line, error.position.column, error.message
        ))
    })
}

// Number lexemes are converted only when the schema asks for them. Unknown
// properties remain legal, and duplicate properties fail when an object is read.
pub(super) struct SnapshotJson<'a> {
    value: &'a LocatedData,
    path: String,
}

impl<'a> SnapshotJson<'a> {
    pub(super) fn root(value: &'a LocatedValue) -> Self {
        Self {
            value: &value.data,
            path: "snapshot".into(),
        }
    }

    pub(super) fn is_null(&self) -> bool {
        matches!(self.value, LocatedData::Null)
    }

    pub(super) fn field(&self, key: &str) -> Result<Self, RuntimeError> {
        self.find_field(key)?
            .ok_or_else(|| self.error(format_args!("missing field '{key}'")))
    }

    pub(super) fn find_field(&self, key: &str) -> Result<Option<Self>, RuntimeError> {
        let LocatedData::Object(fields) = self.value else {
            return Err(self.error("expected an object"));
        };
        let mut names = HashSet::with_capacity(fields.len());
        let mut found = None;
        for field in fields {
            if !names.insert((&field.name, &field.unpaired_name)) {
                return Err(self.error(format_args!("duplicate field '{}'", field.name)));
            }
            if field.name == key && field.unpaired_name.is_none() {
                found = Some(Self {
                    value: &field.value.data,
                    path: format!("{}.{key}", self.path),
                });
            }
        }
        Ok(found)
    }

    pub(super) fn elements(&self) -> Result<Vec<Self>, RuntimeError> {
        let LocatedData::Array(values) = self.value else {
            return Err(self.error("expected an array"));
        };
        Ok(values
            .iter()
            .enumerate()
            .map(|(index, value)| Self {
                value: &value.data,
                path: format!("{}[{index}]", self.path),
            })
            .collect())
    }

    pub(super) fn string(&self) -> Result<&'a str, RuntimeError> {
        match self.value {
            LocatedData::String(text, _) => Ok(text),
            _ => Err(self.error("expected a string")),
        }
    }

    pub(super) fn unpaired_units(&self) -> Option<&'a [u16]> {
        match self.value {
            LocatedData::String(_, units) => units.as_deref(),
            _ => None,
        }
    }

    pub(super) fn optional_string(&self) -> Result<Option<&'a str>, RuntimeError> {
        if self.is_null() {
            Ok(None)
        } else {
            self.string().map(Some)
        }
    }

    pub(super) fn bool(&self) -> Result<bool, RuntimeError> {
        match self.value {
            LocatedData::Bool(value) => Ok(*value),
            _ => Err(self.error("expected a boolean")),
        }
    }

    pub(super) fn long(&self, min: i64, max: i64) -> Result<i64, RuntimeError> {
        match self.value {
            LocatedData::Number(text) => text.parse::<i64>().ok(),
            _ => None,
        }
        .filter(|value| (min..=max).contains(value))
        .ok_or_else(|| self.error(format_args!("expected an integer in the range {min}–{max}")))
    }

    pub(super) fn int(&self, min: i32, max: i32) -> Result<i32, RuntimeError> {
        self.long(min.into(), max.into()).map(|value| value as i32)
    }

    pub(super) fn double(&self) -> Result<f64, RuntimeError> {
        match self.value {
            LocatedData::Number(text) => dotnet::parse_f64(text),
            _ => None,
        }
        .filter(|value| value.is_finite())
        .ok_or_else(|| self.error("expected a finite number"))
    }

    pub(super) fn optional_double(&self) -> Result<Option<f64>, RuntimeError> {
        if self.is_null() {
            Ok(None)
        } else {
            self.double().map(Some)
        }
    }

    pub(super) fn error(&self, reason: impl fmt::Display) -> RuntimeError {
        RuntimeError::snapshot(format!(
            "Cannot restore session snapshot at {}. {reason}.",
            self.path
        ))
    }
}

/// A saved C# string can contain isolated UTF-16 surrogates. Keep those units
/// for equality and re-export while exposing a UTF-8 view to the Rust host.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct SavedText {
    display: String,
    unpaired: Option<Box<[u16]>>,
}

impl SavedText {
    pub(super) fn read(value: &SnapshotJson<'_>) -> Result<Self, RuntimeError> {
        Ok(Self {
            display: value.string()?.into(),
            unpaired: value.unpaired_units().map(Box::from),
        })
    }

    pub(super) fn as_str(&self) -> &str {
        &self.display
    }

    pub(super) fn is_empty(&self) -> bool {
        self.display.is_empty()
    }

    pub(super) fn is_unpaired(&self) -> bool {
        self.unpaired.is_some()
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        self.unpaired.is_none() && self.display == text
    }

    pub(super) fn to_json(&self) -> Json {
        match &self.unpaired {
            Some(units) => Json::Utf16String(units.to_vec()),
            None => self.display.as_str().into(),
        }
    }

    pub(super) fn into_string(self) -> String {
        self.display
    }

    pub(super) fn units(&self) -> impl Iterator<Item = u16> + '_ {
        let valid = self.unpaired.is_none().then_some(self.display.as_str());
        let unpaired = self.unpaired.as_deref().unwrap_or_default();
        valid
            .into_iter()
            .flat_map(str::encode_utf16)
            .chain(unpaired.iter().copied())
    }

    pub(super) fn ignore_case_key(&self) -> Vec<u16> {
        let mut key = Vec::with_capacity(self.display.len());
        for unit in char::decode_utf16(self.units()) {
            match unit {
                Ok(c) => key.extend_from_slice(dotnet::ordinal_upper(c).encode_utf16(&mut [0; 2])),
                Err(error) => key.push(error.unpaired_surrogate()),
            }
        }
        key
    }
}

impl From<String> for SavedText {
    fn from(display: String) -> Self {
        Self {
            display,
            unpaired: None,
        }
    }
}

impl From<&str> for SavedText {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

impl fmt::Display for SavedText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

pub(super) fn number(value: f64) -> Json {
    Json::Number(dotnet::format_f64(value))
}

pub(super) fn optional<T: Into<Json>>(value: Option<T>) -> Json {
    value.map_or(Json::Null, Into::into)
}

pub(super) fn write(value: &Json) -> String {
    value.stringify_with(quote)
}

fn quote(output: &mut String, text: &str) -> fmt::Result {
    quote_text(output, text)
}

pub(super) fn quote_text(output: &mut impl fmt::Write, text: &str) -> fmt::Result {
    // Keep the reference writer's UTF-16 escaping. Printable BMP text can go
    // straight to the output in runs, including the common CJK dialogue case.
    output.write_char('"')?;
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        // A byte at or above F0 starts a supplementary scalar in valid UTF-8.
        if !matches!(byte, b'"' | b'\\' | 0..=31 | 0xf0..) {
            continue;
        }
        output.write_str(&text[start..index])?;
        start = index + 1;
        match byte {
            b'"' => output.write_str("\\\"")?,
            b'\\' => output.write_str("\\\\")?,
            0..=31 => write!(output, "\\u{byte:04x}")?,
            _ => {
                let character = text[index..].chars().next().expect("valid UTF-8");
                for unit in character.encode_utf16(&mut [0; 2]) {
                    write!(output, "\\u{unit:04x}")?;
                }
                start = index + character.len_utf8();
            }
        }
    }
    output.write_str(&text[start..])?;
    output.write_char('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_writer_matches_utf16_escaping_and_round_trip_numbers() {
        let json = Json::Array(vec![
            "\"\\\n\t\0𐐀◆日本語<>&'".into(),
            number(-0.0),
            number(1e-5),
            number(1e16),
            number(1e17),
        ]);
        assert_eq!(
            write(&json),
            r#"["\"\\\u000a\u0009\u0000\ud801\udc00◆日本語<>&'",-0,1E-05,10000000000000000,1E+17]"#
        );
    }

    #[test]
    fn snapshot_reader_preserves_paths_and_tokenizer_positions() {
        let error = read("{\r\n\"😀\"!").unwrap_err();
        assert_eq!(
            error.message,
            "Invalid session snapshot JSON at 2:5. Expected ':' after the JSON property name."
        );

        let json = read(r#"{"lanes":[{"id":"root","ignored":0,"ignored":1}]}"#).unwrap();
        let root = SnapshotJson::root(&json);
        let lane = &root.field("lanes").unwrap().elements().unwrap()[0];
        let error = lane.field("id").err().unwrap();
        assert_eq!(
            error.message,
            "Cannot restore session snapshot at snapshot.lanes[0]. duplicate field 'ignored'."
        );
    }

    #[test]
    fn snapshot_reader_distinguishes_unpaired_surrogates_from_replacement_characters() {
        let json = read(r#"{"\ud800":0,"\ud801":1,"\ufffd":2,"id":"\ud800A\ud801","equivalent":"\ud800a\ud801"}"#).unwrap();
        let root = SnapshotJson::root(&json);
        let id = SavedText::read(&root.field("id").unwrap()).unwrap();
        let equivalent = SavedText::read(&root.field("equivalent").unwrap()).unwrap();
        assert_eq!(id.units().collect::<Vec<_>>(), vec![0xd800, 65, 0xd801]);
        assert_eq!(id.as_str(), "�A�");
        assert!(!id.matches("�A�"));
        assert_eq!(id.ignore_case_key(), equivalent.ignore_case_key());
        assert_ne!(
            id.ignore_case_key(),
            SavedText::from("�A�").ignore_case_key()
        );
        assert_eq!(write(&id.to_json()), r#""\ud800A\ud801""#);
    }
}
