//! City voices (task #401): the only events that carry post text.
//!
//! They still carry no handle, DID, name, link or post id. The author and the post are named by keyed fingerprints,
//! made by the reader before an event exists. Mentions and links are removed from the text before it gets here.

use crate::Timestamp;
use serde::{Deserialize, Serialize};

/// One Bluesky post. Table `bsky_posts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BskyPost {
    pub author_key: String,
    pub post_key: String,
    pub event_time: Timestamp,
    pub ingest_time: Timestamp,
    pub text: String,
    pub langs: Vec<String>,
    pub hashtags: Vec<String>,
}

/// A deleted post. Removes the row of `bsky_posts` and is kept in `bsky_post_deletes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BskyPostDelete {
    pub event_time: Timestamp,
    pub author_key: String,
    pub post_key: String,
}

/// A deleted account. Table `bsky_account_deletes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BskyAccountDelete {
    pub event_time: Timestamp,
    pub author_key: String,
}
