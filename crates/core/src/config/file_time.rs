//! A wait's or a repeat's time in a file: a number of milliseconds, or `"default"`, this PC's ([`crate::times`]).

use std::ops::RangeInclusive;
use std::time::Duration;

use serde::Deserialize;
use serde::de::{Error, Visitor};

pub(super) const DEFAULT: &str = "default";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileTime {
    Default,
    Ms(u64),
}

impl FileTime {
    /// None: at the default.
    pub fn own(self, key: &str, range: &RangeInclusive<u64>) -> Result<Option<Duration>, String> {
        match self {
            Self::Default => Ok(None),
            Self::Ms(ms) => {
                crate::limits::check(key, ms, range).map(|ms| Some(Duration::from_millis(ms)))
            }
        }
    }
}

/// As a file writes it.
pub(super) fn text(own: Option<Duration>) -> String {
    match own {
        None => format!("\"{DEFAULT}\""),
        Some(d) => d.as_millis().to_string(),
    }
}

impl<'de> Deserialize<'de> for FileTime {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Read;
        impl Visitor<'_> for Read {
            type Value = FileTime;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "a number of milliseconds or \"{DEFAULT}\"")
            }

            fn visit_u64<E: Error>(self, ms: u64) -> Result<FileTime, E> {
                Ok(FileTime::Ms(ms))
            }

            fn visit_i64<E: Error>(self, ms: i64) -> Result<FileTime, E> {
                u64::try_from(ms)
                    .map(FileTime::Ms)
                    .map_err(|_| E::invalid_value(serde::de::Unexpected::Signed(ms), &self))
            }

            fn visit_str<E: Error>(self, s: &str) -> Result<FileTime, E> {
                match s {
                    DEFAULT => Ok(FileTime::Default),
                    _ => Err(E::invalid_value(serde::de::Unexpected::Str(s), &self)),
                }
            }
        }
        d.deserialize_any(Read)
    }
}
