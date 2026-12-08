use std::fmt;

#[cfg(feature = "snapshots")]
use super::{snapshot_json::SnapshotJson, RuntimeError};
#[cfg(feature = "snapshots")]
use crate::{dotnet, json::Json};

/// A saved C# string can contain isolated UTF-16 surrogates. Keep those units
/// for equality and re-export while exposing a UTF-8 view to the Rust host.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct SavedText {
    display: String,
    #[cfg(feature = "snapshots")]
    unpaired: Option<Box<[u16]>>,
}

impl SavedText {
    #[cfg(feature = "snapshots")]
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

    #[cfg(feature = "snapshots")]
    pub(super) fn is_unpaired(&self) -> bool {
        self.unpaired.is_some()
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        #[cfg(feature = "snapshots")]
        if self.unpaired.is_some() {
            return false;
        }
        self.display == text
    }

    #[cfg(feature = "snapshots")]
    pub(super) fn to_json(&self) -> Json {
        match &self.unpaired {
            Some(units) => Json::Utf16String(units.to_vec()),
            None => self.display.as_str().into(),
        }
    }

    #[cfg(feature = "snapshots")]
    pub(super) fn into_string(self) -> String {
        self.display
    }

    #[cfg(feature = "snapshots")]
    pub(super) fn units(&self) -> impl Iterator<Item = u16> + '_ {
        let valid = self.unpaired.is_none().then_some(self.display.as_str());
        let unpaired = self.unpaired.as_deref().unwrap_or_default();
        valid
            .into_iter()
            .flat_map(str::encode_utf16)
            .chain(unpaired.iter().copied())
    }

    #[cfg(feature = "snapshots")]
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
            #[cfg(feature = "snapshots")]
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
