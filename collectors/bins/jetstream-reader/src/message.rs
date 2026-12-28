//! One Jetstream message turned into a record for the `bsky_*` tables: every post and every deletion. No city matching
//! happens here; Flink does it.
//!
//! The DID and the record key are read only to make two keyed fingerprints, and never leave this module. Mentions and
//! links are cut out of the text, so no handle or address is stored. Names written as ordinary words stay.

use event_model::{BskyAccountDelete, BskyPost, BskyPostDelete, Timestamp};
use fluss_writer::Record;
use ring::hmac;
use serde::Deserialize;

pub const POST_COLLECTION: &str = "app.bsky.feed.post";
const MIN_KEY_BYTES: usize = 32;
const MAX_TEXT_BYTES: usize = 8_000;
const MAX_LANGS: usize = 3;
const MAX_HASHTAGS: usize = 20;
const MAX_HASHTAG_BYTES: usize = 200;

#[derive(Deserialize)]
struct Envelope {
    did: Option<String>,
    time_us: Option<i64>,
    kind: Option<String>,
    commit: Option<Commit>,
    account: Option<Account>,
}

#[derive(Deserialize)]
struct Account {
    status: Option<String>,
}

#[derive(Deserialize)]
struct Commit {
    operation: Option<String>,
    collection: Option<String>,
    rkey: Option<String>,
    record: Option<PostRecord>,
}

#[derive(Deserialize)]
struct PostRecord {
    text: Option<String>,
    langs: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    facets: Option<Vec<Facet>>,
}

#[derive(Deserialize)]
struct Facet {
    index: Option<Span>,
    #[serde(default)]
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Span {
    #[serde(rename = "byteStart")]
    start: usize,
    #[serde(rename = "byteEnd")]
    end: usize,
}

#[derive(Deserialize)]
struct Feature {
    #[serde(rename = "$type")]
    kind: Option<String>,
    tag: Option<String>,
}

/// What one message is. Every well-formed message moves the cursor.
#[derive(Debug, PartialEq)]
pub enum Message {
    /// A post, a deleted post or a deleted account.
    Record { time_us: i64, record: Record },
    /// Anything else: another kind of record, an identity event, an account that only changed.
    Other { time_us: i64 },
    /// Not the JSON of a Jetstream message, or without `time_us`.
    Malformed,
}

/// Parses messages. Holds the secret key of the fingerprints, which is never logged.
#[derive(Clone)]
pub struct Parser {
    key: hmac::Key,
}

impl Parser {
    /// `None` when the secret is too short.
    pub fn new(secret: &str) -> Option<Self> {
        (secret.len() >= MIN_KEY_BYTES).then(|| Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes()),
        })
    }

    /// Stands in while a configuration error is being reported; the process exits before it parses anything.
    pub fn unusable() -> Self {
        Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, &[]),
        }
    }

    fn fingerprint(&self, parts: &[&str]) -> String {
        let tag = hmac::sign(&self.key, parts.join("\0").as_bytes());
        tag.as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn parse(&self, raw: &str, now: Timestamp) -> Message {
        let Ok(envelope) = serde_json::from_str::<Envelope>(raw) else {
            return Message::Malformed;
        };
        let Some(time_us) = envelope.time_us else {
            return Message::Malformed;
        };
        match self.record(envelope, time_us, now) {
            Some(record) => Message::Record { time_us, record },
            None => Message::Other { time_us },
        }
    }

    fn record(&self, envelope: Envelope, time_us: i64, now: Timestamp) -> Option<Record> {
        let did = envelope.did.filter(|d| !d.is_empty())?;
        let event_time = Timestamp::from_millis(time_us / 1_000);
        let author_key = self.fingerprint(&["author", &did]);
        match envelope.kind.as_deref()? {
            // Deactivated and suspended accounts can come back, and nothing of a single account is ever shown.
            "account" => matches!(
                envelope.account?.status.as_deref(),
                Some("deleted" | "takendown")
            )
            .then_some(Record::BskyAccountDelete(BskyAccountDelete {
                event_time,
                author_key,
            })),
            "commit" => {
                let commit = envelope.commit?;
                if commit.collection.as_deref() != Some(POST_COLLECTION) {
                    return None;
                }
                let post_key = self.fingerprint(&["post", &did, &commit.rkey?]);
                match commit.operation.as_deref()? {
                    "delete" => Some(Record::BskyPostDelete(BskyPostDelete {
                        event_time,
                        author_key,
                        post_key,
                    })),
                    // An edited post replaces its row.
                    "create" | "update" => {
                        let record = commit.record?;
                        let text = record.text?;
                        let facets = record.facets.unwrap_or_default();
                        let mut langs = record.langs.unwrap_or_default();
                        langs.truncate(MAX_LANGS);
                        Some(Record::BskyPost(BskyPost {
                            author_key,
                            post_key,
                            event_time,
                            ingest_time: now,
                            hashtags: hashtags(&facets, record.tags.unwrap_or_default()),
                            text: scrub(&text, &facets),
                            langs,
                        }))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

fn hashtags(facets: &[Facet], tags: Vec<String>) -> Vec<String> {
    let in_text = facets
        .iter()
        .flat_map(|f| &f.features)
        .filter(|f| f.kind.as_deref() == Some("app.bsky.richtext.facet#tag"))
        .filter_map(|f| f.tag.clone());
    let mut out: Vec<String> = Vec::new();
    for tag in in_text.chain(tags) {
        let tag = tag.trim_start_matches('#').to_lowercase();
        if !tag.is_empty() && tag.len() <= MAX_HASHTAG_BYTES && !out.contains(&tag) {
            out.push(tag);
        }
        if out.len() == MAX_HASHTAGS {
            break;
        }
    }
    out
}

/// The text without mentions and links: first the spans the post itself marks, then any word that still looks like one.
fn scrub(text: &str, facets: &[Facet]) -> String {
    let marked: Vec<&Span> = facets
        .iter()
        .filter(|f| {
            f.features.iter().any(|x| {
                matches!(
                    x.kind.as_deref(),
                    Some("app.bsky.richtext.facet#mention" | "app.bsky.richtext.facet#link")
                )
            })
        })
        .filter_map(|f| f.index.as_ref())
        .collect();
    let kept: String = text
        .char_indices()
        .filter(|(at, _)| !marked.iter().any(|s| (s.start..s.end).contains(at)))
        .map(|(_, c)| c)
        .collect();
    let mut out = String::with_capacity(kept.len());
    for word in kept.split_whitespace() {
        if looks_like_address(word) {
            continue;
        }
        if out.len() + word.len() + 1 > MAX_TEXT_BYTES {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// A mention, a web or mail address, or a bare domain such as `example.com/page`.
fn looks_like_address(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '@' && c != '/');
    if word.contains("://") || word.contains("did:") || (word.contains('@') && word.len() > 1) {
        return true;
    }
    let host = word.split('/').next().unwrap_or_default();
    host.rsplit_once('.').is_some_and(|(name, end)| {
        !name.is_empty()
            && (2..=24).contains(&end.len())
            && end.chars().all(|c| c.is_ascii_alphabetic())
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "test-secret-that-is-long-enough-000";

    fn parser() -> Parser {
        Parser::new(SECRET).unwrap()
    }

    fn message(operation: &str, record: serde_json::Value) -> String {
        serde_json::json!({
            "did": "did:plc:someone", "time_us": 1_700_000_000_000_000i64, "kind": "commit",
            "commit": {"operation": operation, "collection": POST_COLLECTION, "rkey": "3kabc", "record": record}
        })
        .to_string()
    }

    fn make(raw: &str) -> Option<Record> {
        match parser().parse(raw, Timestamp::from_millis(5)) {
            Message::Record { record, .. } => Some(record),
            _ => None,
        }
    }

    #[test]
    fn a_short_secret_is_refused() {
        assert!(Parser::new("short").is_none());
    }

    #[test]
    fn a_post_keeps_text_languages_and_hashtags_but_no_identity() {
        let raw = message(
            "create",
            serde_json::json!({
                "text": "Snow in Halifax #Snow", "langs": ["en"], "tags": ["halifax"],
                "facets": [{"index": {"byteStart": 16, "byteEnd": 21},
                            "features": [{"$type": "app.bsky.richtext.facet#tag", "tag": "Snow"}]}]
            }),
        );
        let Some(Record::BskyPost(post)) = make(&raw) else {
            panic!("not a post")
        };
        assert_eq!(post.text, "Snow in Halifax #Snow");
        assert_eq!(post.hashtags, ["snow", "halifax"]);
        assert_eq!(post.langs, ["en"]);
        assert_eq!((post.author_key.len(), post.post_key.len()), (64, 64));
        let all = serde_json::to_string(&post).unwrap();
        for leak in ["did:", "someone", "3kabc"] {
            assert!(!all.contains(leak), "{leak} in {all}");
        }
    }

    #[test]
    fn mentions_and_links_are_cut_from_the_text() {
        let text = "Hi @ann.bsky.social see example.com/a and https://x.org/y, mail me@host.ca. Cold today.";
        let start = text.find("example.com").unwrap();
        let raw = message(
            "create",
            serde_json::json!({"text": text, "facets": [{"index": {"byteStart": start, "byteEnd": start + 13},
                "features": [{"$type": "app.bsky.richtext.facet#link", "uri": "https://example.com/a"}]}]}),
        );
        let Some(Record::BskyPost(post)) = make(&raw) else {
            panic!("not a post")
        };
        assert_eq!(post.text, "Hi see and mail Cold today.");
    }

    #[test]
    fn a_deletion_names_the_same_keys_as_the_post() {
        let Some(Record::BskyPost(post)) =
            make(&message("create", serde_json::json!({"text": "a"})))
        else {
            panic!("not a post")
        };
        let delete = serde_json::json!({
            "did": "did:plc:someone", "time_us": 9_000, "kind": "commit",
            "commit": {"operation": "delete", "collection": POST_COLLECTION, "rkey": "3kabc"}
        });
        let Some(Record::BskyPostDelete(gone)) = make(&delete.to_string()) else {
            panic!("not a deletion")
        };
        assert_eq!(
            (gone.author_key, gone.post_key),
            (post.author_key, post.post_key)
        );
    }

    #[test]
    fn only_deleted_or_taken_down_accounts_are_removed() {
        let account = |status: &str| {
            serde_json::json!({"did": "did:plc:someone", "time_us": 9_000, "kind": "account",
                "account": {"active": false, "status": status}})
            .to_string()
        };
        for status in ["deleted", "takendown"] {
            assert!(matches!(
                make(&account(status)),
                Some(Record::BskyAccountDelete(_))
            ));
        }
        for status in ["deactivated", "suspended"] {
            assert_eq!(make(&account(status)), None);
        }
    }

    #[test]
    fn other_records_move_the_cursor_and_garbage_does_not() {
        let like = serde_json::json!({"did": "d", "time_us": 7, "kind": "commit",
            "commit": {"operation": "create", "collection": "app.bsky.feed.like", "rkey": "k"}});
        let parse = |raw: &str| parser().parse(raw, Timestamp::from_millis(5));
        assert_eq!(parse(&like.to_string()), Message::Other { time_us: 7 });
        for raw in ["", "not json", "[]", "{}", r#"{"kind":"commit"}"#, "null"] {
            assert_eq!(parse(raw), Message::Malformed, "{raw:?}");
        }
    }
}
