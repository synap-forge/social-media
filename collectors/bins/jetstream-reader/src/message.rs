//! One Jetstream message, reduced to what the extractor needs.
//!
//! A Jetstream message carries the author's DID, the record key and the content id next to the post. They are never
//! copied into a field here: serde skips what the structs below do not name, so nothing but the cursor time, the
//! language tags and the text (which the extractor reads and the caller then drops) leaves this module.

use serde::Deserialize;

#[derive(Deserialize)]
struct Envelope {
    time_us: Option<i64>,
    kind: Option<String>,
    commit: Option<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    operation: Option<String>,
    collection: Option<String>,
    record: Option<Record>,
}

#[derive(Deserialize)]
struct Record {
    text: Option<String>,
    langs: Option<Vec<String>>,
}

/// What one message is.
#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    /// A new post. `post_text` is read by the extractor and then dropped.
    Post {
        time_us: i64,
        post_text: String,
        langs: Vec<String>,
    },
    /// Anything else (an identity or account event, a delete, an edit, another kind of record). Still moves the cursor.
    Other { time_us: i64 },
    /// Not the JSON of a Jetstream message, or without `time_us`.
    Malformed,
}

pub const POST_COLLECTION: &str = "app.bsky.feed.post";

pub fn parse(raw: &str) -> Message {
    let Ok(envelope) = serde_json::from_str::<Envelope>(raw) else {
        return Message::Malformed;
    };
    let Some(time_us) = envelope.time_us else {
        return Message::Malformed;
    };
    let is_new_post = envelope.kind.as_deref() == Some("commit")
        && envelope.commit.as_ref().is_some_and(|c| {
            c.operation.as_deref() == Some("create")
                && c.collection.as_deref() == Some(POST_COLLECTION)
        });
    if !is_new_post {
        return Message::Other { time_us };
    }
    match envelope.commit.and_then(|c| c.record) {
        Some(Record {
            text: Some(post_text),
            langs,
        }) => Message::Post {
            time_us,
            post_text,
            langs: langs.unwrap_or_default(),
        },
        _ => Message::Other { time_us },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POST: &str = r#"{"did":"did:plc:abc","time_us":1725911162329308,"kind":"commit","commit":{"rev":"3l","operation":"create","collection":"app.bsky.feed.post","rkey":"3l4","record":{"$type":"app.bsky.feed.post","createdAt":"2024-09-09T19:46:02.102Z","langs":["en","fr"],"text":"Snow in Halifax","facets":[{"index":{"byteStart":0}}]},"cid":"bafy"}}"#;

    #[test]
    fn a_new_post_gives_text_and_language_tags() {
        assert_eq!(
            parse(POST),
            Message::Post {
                time_us: 1725911162329308,
                post_text: "Snow in Halifax".into(),
                langs: vec!["en".into(), "fr".into()],
            }
        );
    }

    #[test]
    fn a_post_without_language_tags_still_parses() {
        let raw = POST.replace(r#""langs":["en","fr"],"#, "");
        match parse(&raw) {
            Message::Post { langs, .. } => assert!(langs.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn deletes_updates_and_other_records_are_not_posts_but_move_the_cursor() {
        for (from, to) in [
            (r#""operation":"create""#, r#""operation":"delete""#),
            (r#""operation":"create""#, r#""operation":"update""#),
            ("app.bsky.feed.post\",\"rkey", "app.bsky.feed.like\",\"rkey"),
            (r#""kind":"commit""#, r#""kind":"identity""#),
        ] {
            let raw = POST.replace(from, to);
            assert_ne!(raw, POST, "the replacement {from} did not apply");
            assert_eq!(
                parse(&raw),
                Message::Other {
                    time_us: 1725911162329308
                },
                "{to}"
            );
        }
    }

    #[test]
    fn a_delete_has_no_record() {
        let raw = r#"{"did":"d","time_us":5,"kind":"commit","commit":{"operation":"delete","collection":"app.bsky.feed.post","rkey":"x"}}"#;
        assert_eq!(parse(raw), Message::Other { time_us: 5 });
    }

    #[test]
    fn a_post_record_without_text_is_not_a_post() {
        let raw = r#"{"did":"d","time_us":7,"kind":"commit","commit":{"operation":"create","collection":"app.bsky.feed.post","record":{"createdAt":"x"}}}"#;
        assert_eq!(parse(raw), Message::Other { time_us: 7 });
    }

    #[test]
    fn garbage_is_malformed() {
        for raw in ["", "not json", "[]", "{}", r#"{"kind":"commit"}"#, "null"] {
            assert_eq!(parse(raw), Message::Malformed, "{raw:?}");
        }
    }

    #[test]
    fn escapes_and_unicode_in_the_text_are_decoded() {
        let raw = r#"{"time_us":9,"kind":"commit","commit":{"operation":"create","collection":"app.bsky.feed.post","record":{"text":"Verglas \u00e0 Montr\u00e9al \ud83e\udd76 \"vraiment\"","langs":["fr"]}}}"#;
        match parse(raw) {
            Message::Post { post_text, .. } => {
                assert_eq!(post_text, "Verglas à Montréal 🥶 \"vraiment\"")
            }
            other => panic!("{other:?}"),
        }
    }
}
