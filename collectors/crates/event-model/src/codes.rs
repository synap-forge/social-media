//! Text-like values with a strict shape.
//!
//! Each type holds a short string that must pass a length and character check when it is built (and when it is
//! deserialized). A post does not fit: it is too long, or it has spaces and punctuation. The inner string is private,
//! so there is no way to build one without the check.
//!
//! This is a second line of defense. The first is that no event has a field meant for post text at all.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a value was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidValue {
    kind: &'static str,
    reason: &'static str,
}

impl fmt::Display for InvalidValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {}: {}", self.kind, self.reason)
    }
}

impl std::error::Error for InvalidValue {}

macro_rules! code_type {
    ($(#[$doc:meta])* $name:ident, $kind:literal, $min:expr, $max:expr, $allowed:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub const MIN_LEN: usize = $min;
            pub const MAX_LEN: usize = $max;

            /// Checks the length and the characters, then wraps the value.
            pub fn new(value: impl Into<String>) -> Result<Self, InvalidValue> {
                let value: String = value.into();
                let allowed: fn(char) -> bool = $allowed;
                let len = value.chars().count();
                if len < Self::MIN_LEN {
                    return Err(InvalidValue { kind: $kind, reason: "too short" });
                }
                if len > Self::MAX_LEN {
                    return Err(InvalidValue { kind: $kind, reason: "too long" });
                }
                if !value.chars().all(allowed) {
                    return Err(InvalidValue { kind: $kind, reason: "contains a character that is not allowed" });
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidValue;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

code_type!(
    /// A watchlist place id, for example a GeoNames id as text. Letters, digits, `_` and `-`, up to 32 characters.
    PlaceId,
    "place id",
    1,
    32,
    |c| c.is_ascii_alphanumeric() || c == '_' || c == '-'
);

code_type!(
    /// A weather topic code from the keyword files, for example `storm` or `heat`. Lower-case letters and `_`,
    /// up to 24 characters.
    TopicCode,
    "topic code",
    1,
    24,
    |c| c.is_ascii_lowercase() || c == '_'
);

code_type!(
    /// A language code: two or three lower-case letters, `und` when it could not be detected.
    LanguageCode,
    "language code",
    2,
    3,
    |c| c.is_ascii_lowercase()
);

code_type!(
    /// A CAP alert identifier, as the issuer wrote it (letters, digits and `. : _ -`), up to 128 characters.
    AlertId,
    "alert id",
    1,
    128,
    |c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '_' | '-')
);

code_type!(
    /// The official event name of an alert, for example `wind warning`. It comes from the alert issuer, never from a
    /// post. Letters (any script), digits, spaces and `- / ( ) , . '`, up to 80 characters.
    EventName,
    "event name",
    1,
    80,
    |c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '/' | '(' | ')' | ',' | '.' | '\'')
);

code_type!(
    /// A USGS earthquake event id, for example `us7000abcd`. Letters and digits, up to 32 characters.
    QuakeId,
    "quake id",
    1,
    32,
    |c| c.is_ascii_alphanumeric()
);

code_type!(
    /// A USGS magnitude type, for example `ml` or `mww`. Lower-case letters, digits and `_`, up to 8 characters.
    MagnitudeType,
    "magnitude type",
    1,
    8,
    |c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
);

#[cfg(test)]
mod tests {
    use super::*;

    const A_POST: &str = "Wow, the wind in Vancouver is crazy right now!! @someone check this out #storm https://example.com/x";

    #[test]
    fn accepts_normal_values() {
        assert!(PlaceId::new("6173331").is_ok());
        assert!(PlaceId::new("ca-van_1").is_ok());
        assert!(TopicCode::new("storm").is_ok());
        assert!(TopicCode::new("heat_wave").is_ok());
        assert!(LanguageCode::new("en").is_ok());
        assert!(LanguageCode::new("und").is_ok());
        assert!(AlertId::new("urn:oid:2.49.0.1.124.1234567.2026").is_ok());
        assert!(EventName::new("wind warning").is_ok());
        assert!(EventName::new("avertissement de vent").is_ok());
        assert!(QuakeId::new("us7000abcd").is_ok());
        assert!(MagnitudeType::new("mww").is_ok());
    }

    #[test]
    fn rejects_empty_and_too_long() {
        assert!(PlaceId::new("").is_err());
        assert!(PlaceId::new("x".repeat(33)).is_err());
        assert!(TopicCode::new("a".repeat(25)).is_err());
        assert!(LanguageCode::new("e").is_err());
        assert!(LanguageCode::new("engl").is_err());
        assert!(AlertId::new("a".repeat(129)).is_err());
        assert!(EventName::new("a".repeat(81)).is_err());
    }

    #[test]
    fn rejects_wrong_characters() {
        assert!(PlaceId::new("new york").is_err());
        assert!(TopicCode::new("Storm").is_err());
        assert!(TopicCode::new("storm!").is_err());
        assert!(LanguageCode::new("EN").is_err());
        assert!(QuakeId::new("us 7000").is_err());
        assert!(EventName::new("wind <warning>").is_err());
        assert!(MagnitudeType::new("M W").is_err());
    }

    #[test]
    fn a_post_does_not_fit_into_any_code_type() {
        assert!(PlaceId::new(A_POST).is_err());
        assert!(TopicCode::new(A_POST).is_err());
        assert!(LanguageCode::new(A_POST).is_err());
        assert!(AlertId::new(A_POST).is_err());
        assert!(EventName::new(A_POST).is_err());
        assert!(QuakeId::new(A_POST).is_err());
        assert!(MagnitudeType::new(A_POST).is_err());
    }

    #[test]
    fn a_handle_or_did_does_not_fit_where_it_matters() {
        // The post event only has PlaceId, TopicCode and LanguageCode.
        for value in [
            "did:plc:abcdefghijklmnopqrstuvwx",
            "@alice.bsky.social",
            "alice.bsky.social",
        ] {
            assert!(PlaceId::new(value).is_err(), "{value}");
            assert!(TopicCode::new(value).is_err(), "{value}");
            assert!(LanguageCode::new(value).is_err(), "{value}");
        }
    }

    #[test]
    fn deserializing_checks_too() {
        let ok: Result<TopicCode, _> = serde_json::from_str("\"storm\"");
        assert!(ok.is_ok());
        let bad: Result<TopicCode, _> = serde_json::from_str("\"this is a whole sentence\"");
        assert!(bad.is_err());
    }

    #[test]
    fn serializes_as_a_plain_string() {
        let json = serde_json::to_string(&PlaceId::new("6173331").unwrap()).unwrap();
        assert_eq!(json, "\"6173331\"");
    }
}
