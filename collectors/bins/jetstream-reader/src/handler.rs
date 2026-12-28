//! Turns one Jetstream message into a record for the writer, and counts what happened (never what was said).

use crate::message::{Message, Parser};
use cursor_store::CursorNotes;
use event_model::Timestamp;
use fluss_writer::{Record, Writer};

/// What the reader did since it started. Counts only.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counters {
    pub messages: u64,
    pub posts: u64,
    pub post_deletes: u64,
    pub account_deletes: u64,
    /// Records lost because the writer had stopped.
    pub refused: u64,
    pub malformed: u64,
    /// `time_us` of the newest message, for the lag.
    pub newest_time_us: i64,
}

pub struct Handler {
    parser: Parser,
    pub counters: Counters,
}

impl Handler {
    pub fn new(parser: Parser) -> Self {
        Self {
            parser,
            counters: Counters::default(),
        }
    }

    /// Handles one raw message.
    ///
    /// Waits for room in the writer and only then moves the cursor, so a post or a deletion is not lost when Fluss is
    /// slow: the reader stops reading instead.
    pub async fn handle(
        &mut self,
        raw: &str,
        now: Timestamp,
        writer: &Writer,
        notes: &CursorNotes,
    ) {
        self.counters.messages += 1;
        match self.parser.parse(raw, now) {
            Message::Malformed => self.counters.malformed += 1,
            Message::Other { time_us } => self.advance(time_us, notes),
            Message::Record { time_us, record } => {
                match record {
                    Record::BskyPost(_) => self.counters.posts += 1,
                    Record::BskyPostDelete(_) => self.counters.post_deletes += 1,
                    _ => self.counters.account_deletes += 1,
                }
                if !writer.send(record).await {
                    self.counters.refused += 1;
                }
                self.advance(time_us, notes);
            }
        }
    }

    fn advance(&mut self, time_us: i64, notes: &CursorNotes) {
        self.counters.newest_time_us = self.counters.newest_time_us.max(time_us);
        notes.note(time_us);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cursor_store::{CursorKeeper, MemoryStore};
    use fluss_writer::{Config, FakeSink};
    use std::time::Duration;

    #[tokio::test]
    async fn the_cursor_does_not_pass_a_post_the_writer_cannot_take() {
        let mut handler = Handler::new(Parser::new("test-secret-that-is-long-enough-000").unwrap());
        let sink = FakeSink::new();
        sink.set_failing(true);
        let (writer, _task) = Writer::spawn(
            sink,
            Config {
                buffer_capacity: 1,
                batch_size: 1,
                ..Config::default()
            },
        );
        let (_keeper, notes) = CursorKeeper::new(MemoryStore::new(), "jetstream").unwrap();
        let mut taken = 0;
        for n in 1..=5i64 {
            let raw = serde_json::json!({"did": "d", "time_us": n, "kind": "commit", "commit": {
                "operation": "create", "collection": "app.bsky.feed.post", "rkey": n.to_string(),
                "record": {"text": "a quiet day"}}})
            .to_string();
            let handled = handler.handle(&raw, Timestamp::from_millis(1), &writer, &notes);
            if tokio::time::timeout(Duration::from_millis(200), handled)
                .await
                .is_err()
            {
                break;
            }
            taken = n;
        }
        assert!(taken < 5, "the handler never waited");
        assert_eq!(notes.newest().unwrap_or(0), taken);
        assert_eq!(writer.metrics().dropped, 0);
    }
}
