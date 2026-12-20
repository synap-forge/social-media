//! Turns one Jetstream message into events for the writer, and counts what happened (never what was said).

use crate::message::{self, Message};
use cursor_store::CursorNotes;
use event_model::Timestamp;
use extractor::{Dropped, Extractor};
use fluss_writer::{Record, Writer};

/// What the reader did since it started. Counts only.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counters {
    pub messages: u64,
    pub posts: u64,
    /// Posts that gave at least one event.
    pub matched: u64,
    pub events: u64,
    /// Events the writer refused because its buffer was full.
    pub refused: u64,
    pub malformed: u64,
    pub empty: u64,
    pub other_language: u64,
    pub not_weather: u64,
    pub no_place: u64,
    /// `time_us` of the newest message, for the lag.
    pub newest_time_us: i64,
}

pub struct Handler<'a> {
    extractor: Extractor<'a>,
    pub counters: Counters,
}

impl<'a> Handler<'a> {
    pub fn new(extractor: Extractor<'a>) -> Self {
        Self {
            extractor,
            counters: Counters::default(),
        }
    }

    /// Handles one raw message. The text and the language tags live only inside this call.
    pub fn handle(&mut self, raw: &str, now: Timestamp, writer: &Writer, notes: &CursorNotes) {
        self.counters.messages += 1;
        match message::parse(raw) {
            Message::Malformed => self.counters.malformed += 1,
            Message::Other { time_us } => self.advance(time_us, notes),
            Message::Post {
                time_us,
                post_text,
                langs,
            } => {
                self.advance(time_us, notes);
                self.counters.posts += 1;
                let tags: Vec<&str> = langs.iter().map(String::as_str).collect();
                let seen = Timestamp::from_millis(time_us / 1_000);
                let outcome = self.extractor.post(&post_text, &tags, seen, now);
                match outcome.dropped {
                    Some(Dropped::Empty) => self.counters.empty += 1,
                    Some(Dropped::UnknownLanguage) => self.counters.other_language += 1,
                    Some(Dropped::NotWeather) => self.counters.not_weather += 1,
                    Some(Dropped::NoPlace) => self.counters.no_place += 1,
                    None => {
                        self.counters.matched += 1;
                        for event in outcome.events {
                            self.counters.events += 1;
                            if !writer.try_send(Record::Post(event)) {
                                self.counters.refused += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    fn advance(&mut self, time_us: i64, notes: &CursorNotes) {
        self.counters.newest_time_us = self.counters.newest_time_us.max(time_us);
        notes.note(time_us);
    }
}
