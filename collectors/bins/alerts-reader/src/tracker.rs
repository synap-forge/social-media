//! Turns parsed alerts into the events to write, and remembers which places each alert covered.
//!
//! One `alerts_latest` row exists per (alert, place). An update can shrink the area, so a place that dropped out
//! gets a final row with `expires = sent` (inactive). A `Cancel` ends the alert for every place it covered.

use crate::cap::{self, Cap};
use event_model::codes::PlaceId;
use event_model::codes::{AlertId, EventName};
use event_model::{AlertEvent, MsgType, Timestamp};
use std::collections::{HashMap, HashSet, VecDeque};
use watchlist::Place;

/// How many message identifiers are remembered to drop duplicates (a catch-up replays files we already read).
const SEEN_LIMIT: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// `status` is not `Actual` (for example `Test`).
    NotActual,
    /// The same message identifier was already processed.
    Duplicate,
    /// A message sent earlier than one already processed for the same alert.
    Stale,
    /// The alert id or the event name cannot be stored.
    Unusable,
}

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub events: Vec<AlertEvent>,
    pub skipped: Option<Skip>,
    /// Places that were covered before and are not any more (also counted in `events`).
    pub dropped_places: usize,
}

#[derive(Default)]
pub struct Tracker {
    covered: HashMap<String, HashSet<PlaceId>>,
    last_sent: HashMap<String, Timestamp>,
    seen: HashSet<String>,
    seen_order: VecDeque<String>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Alerts currently tracked as covering at least one place.
    pub fn tracked_alerts(&self) -> usize {
        self.covered.len()
    }

    pub fn process(&mut self, cap: &Cap, places: &[&Place], ingest_time: Timestamp) -> Outcome {
        if cap.status != "Actual" {
            return skip(Skip::NotActual);
        }
        if self.seen.contains(&cap.identifier) {
            return skip(Skip::Duplicate);
        }
        self.remember(&cap.identifier);
        if self
            .last_sent
            .get(&cap.alert_id)
            .is_some_and(|last| *last > cap.sent)
        {
            return skip(Skip::Stale);
        }
        let (Ok(alert_id), Some(event)) =
            (AlertId::new(cap.alert_id.clone()), event_name(&cap.event))
        else {
            return skip(Skip::Unusable);
        };
        self.last_sent.insert(cap.alert_id.clone(), cap.sent);

        let now_covered: HashSet<PlaceId> = places
            .iter()
            .filter(|p| {
                cap.polygons
                    .iter()
                    .any(|ring| cap::contains(ring, p.latitude, p.longitude))
            })
            .map(|p| p.id.clone())
            .collect();
        let before = self.covered.remove(&cap.alert_id).unwrap_or_default();

        let make = |place_id: &PlaceId, ended: bool| AlertEvent {
            sent_time: cap.sent,
            ingest_time,
            alert_id: alert_id.clone(),
            place_id: place_id.clone(),
            msg_type: cap.msg_type,
            event: event.clone(),
            severity: cap.severity,
            urgency: cap.urgency,
            certainty: cap.certainty,
            effective: cap.effective,
            // A place that dropped out of the area ends at the moment of the message.
            expires: if ended { Some(cap.sent) } else { cap.expires },
        };

        let mut events = Vec::new();
        let mut ordered: Vec<&PlaceId> = now_covered.iter().collect();
        ordered.sort();
        for id in ordered {
            events.push(make(id, false));
        }
        let mut dropped: Vec<&PlaceId> = before.difference(&now_covered).collect();
        dropped.sort();
        let dropped_places = dropped.len();
        for id in dropped {
            events.push(make(id, true));
        }
        if cap.msg_type != MsgType::Cancel && !now_covered.is_empty() {
            self.covered.insert(cap.alert_id.clone(), now_covered);
        } else {
            self.last_sent.remove(&cap.alert_id);
        }
        Outcome {
            events,
            skipped: None,
            dropped_places,
        }
    }

    fn remember(&mut self, identifier: &str) {
        if self.seen.insert(identifier.to_string()) {
            self.seen_order.push_back(identifier.to_string());
            if self.seen_order.len() > SEEN_LIMIT
                && let Some(old) = self.seen_order.pop_front()
            {
                self.seen.remove(&old);
            }
        }
    }
}

fn skip(why: Skip) -> Outcome {
    Outcome {
        skipped: Some(why),
        ..Outcome::default()
    }
}

/// The issuer's event name limited to what `EventName` allows; `None` if nothing usable is left.
fn event_name(raw: &str) -> Option<EventName> {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            c.is_alphanumeric() || matches!(c, ' ' | '-' | '/' | '(' | ')' | ',' | '.' | '\'')
        })
        .take(80)
        .collect();
    EventName::new(cleaned.trim().to_string()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cap::parse;
    use std::path::PathBuf;

    fn fixture(name: &str) -> Cap {
        let p: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "fixtures",
            "cap",
            name,
        ]
        .iter()
        .collect();
        parse(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn place(id: &str, lat: f64, lon: f64) -> Place {
        Place {
            id: PlaceId::new(id).unwrap(),
            name: id.to_string(),
            country: "CA".into(),
            admin_area: None,
            latitude: lat,
            longitude: lon,
            timezone: None,
            population: None,
            geonames_id: None,
        }
    }

    fn centre(ring: &[(f64, f64)]) -> (f64, f64) {
        let n = ring.len() as f64;
        (
            ring.iter().map(|p| p.0).sum::<f64>() / n,
            ring.iter().map(|p| p.1).sum::<f64>() / n,
        )
    }

    /// A place at the centre of each of the first `n` areas of `cap` that really lie inside the area.
    fn places_in(cap: &Cap, n: usize) -> Vec<Place> {
        cap.polygons
            .iter()
            .filter_map(|ring| {
                let (lat, lon) = centre(ring);
                cap::contains(ring, lat, lon).then_some((lat, lon))
            })
            .take(n)
            .enumerate()
            .map(|(i, (lat, lon))| place(&format!("p{i}"), lat, lon))
            .collect()
    }

    const EARLY: &str = "T_WWCN16_C_CWHX_202612190318_1286816364.cap";
    const LATE: &str = "T_WWCN16_C_CWHX_202612191950_3002465365.cap";

    fn refs(v: &[Place]) -> Vec<&Place> {
        v.iter().collect()
    }

    #[test]
    fn an_alert_writes_one_event_per_covered_place_and_none_for_others() {
        let cap = fixture(EARLY);
        let mut places = places_in(&cap, 3);
        assert_eq!(
            places.len(),
            3,
            "the fixture has areas with an interior point"
        );
        places.push(place("far", 0.0, 0.0));
        let out = Tracker::new().process(&cap, &refs(&places), Timestamp::from_millis(5));
        assert_eq!(out.skipped, None);
        let ids: Vec<&str> = out.events.iter().map(|e| e.place_id.as_str()).collect();
        assert_eq!(ids, ["p0", "p1", "p2"]);
        let e = &out.events[0];
        assert_eq!(
            (e.sent_time, e.ingest_time, e.msg_type),
            (cap.sent, Timestamp::from_millis(5), cap.msg_type)
        );
        assert_eq!(e.alert_id.as_str(), "urn:oid:2.49.0.1.124.3649889023.2026");
        assert_eq!(e.event.as_str(), "winter storm");
    }

    #[test]
    fn the_real_ending_update_is_inactive_for_every_place() {
        // The real late message of the winter storm chain expires at the moment it was sent: the alert has ended.
        let (early, late) = (fixture(EARLY), fixture(LATE));
        let places = places_in(&early, 8);
        let mut t = Tracker::new();
        let first = t.process(&early, &refs(&places), Timestamp::from_millis(1));
        let second = t.process(&late, &refs(&places), Timestamp::from_millis(2));
        assert!(!first.events.is_empty() && !second.events.is_empty());
        let after = Timestamp::from_millis(late.sent.as_millis() + 1);
        assert!(second.events.iter().all(|e| !e.is_active(after)));
        assert!(
            first.events.iter().all(|e| e.is_active(early.sent)),
            "active when it was issued"
        );
    }

    #[test]
    fn a_dropped_place_gets_a_row_that_expires_at_the_message_time() {
        let mut early = fixture(EARLY);
        let mut late = early.clone();
        late.identifier = "urn:oid:later".into();
        late.sent = Timestamp::from_millis(early.sent.as_millis() + 3_600_000);
        late.expires = Some(Timestamp::from_millis(late.sent.as_millis() + 86_400_000)); // still running
        late.polygons.truncate(1);
        early.polygons.truncate(4);
        let places = places_in(&early, 4);
        let mut t = Tracker::new();
        let first = t.process(&early, &refs(&places), Timestamp::from_millis(1));
        let second = t.process(&late, &refs(&places), Timestamp::from_millis(2));
        let kept: Vec<_> = second
            .events
            .iter()
            .filter(|e| e.expires != Some(late.sent))
            .collect();
        let dropped: Vec<_> = second
            .events
            .iter()
            .filter(|e| e.expires == Some(late.sent))
            .collect();
        assert_eq!(kept.len() + dropped.len(), first.events.len());
        assert_eq!(dropped.len(), second.dropped_places);
        assert!(
            !dropped.is_empty() && !kept.is_empty(),
            "kept {} dropped {}",
            kept.len(),
            dropped.len()
        );
        let now = Timestamp::from_millis(late.sent.as_millis() + 1000);
        assert!(kept.iter().all(|e| e.is_active(now)));
        assert!(dropped.iter().all(|e| !e.is_active(now)));
    }

    #[test]
    fn a_cancel_ends_the_alert_everywhere_it_applied() {
        let early = fixture(EARLY);
        let places = places_in(&early, 4);
        let mut t = Tracker::new();
        let first = t.process(&early, &refs(&places), Timestamp::from_millis(1));
        assert_eq!(t.tracked_alerts(), 1);
        let mut cancel = early.clone();
        cancel.identifier = "urn:oid:cancel".into();
        cancel.msg_type = MsgType::Cancel;
        cancel.sent = Timestamp::from_millis(early.sent.as_millis() + 1000);
        cancel.polygons.clear();
        let out = t.process(&cancel, &refs(&places), Timestamp::from_millis(2));
        assert_eq!(
            out.events.len(),
            first.events.len(),
            "one end row per place that was covered"
        );
        assert!(
            out.events
                .iter()
                .all(|e| e.msg_type == MsgType::Cancel && !e.is_active(Timestamp::from_millis(0)))
        );
        assert_eq!(t.tracked_alerts(), 0);
    }

    #[test]
    fn duplicates_stale_tests_and_unusable_messages_are_skipped() {
        let cap = fixture(EARLY);
        let places = places_in(&cap, 2);
        let mut t = Tracker::new();
        assert_eq!(
            t.process(&cap, &refs(&places), Timestamp::from_millis(1))
                .skipped,
            None
        );
        assert_eq!(
            t.process(&cap, &refs(&places), Timestamp::from_millis(2))
                .skipped,
            Some(Skip::Duplicate)
        );

        let mut older = cap.clone();
        older.identifier = "urn:oid:older".into();
        older.sent = Timestamp::from_millis(cap.sent.as_millis() - 1000);
        assert_eq!(
            t.process(&older, &refs(&places), Timestamp::from_millis(3))
                .skipped,
            Some(Skip::Stale)
        );

        let mut test = cap.clone();
        test.identifier = "urn:oid:test".into();
        test.status = "Test".into();
        assert_eq!(
            t.process(&test, &refs(&places), Timestamp::from_millis(4))
                .skipped,
            Some(Skip::NotActual)
        );

        let mut odd = fixture(LATE);
        odd.alert_id = "has spaces and ü".into();
        assert_eq!(
            Tracker::new()
                .process(&odd, &refs(&places), Timestamp::from_millis(5))
                .skipped,
            Some(Skip::Unusable)
        );
        let mut noname = fixture(LATE);
        noname.event = "<<>>".into();
        assert_eq!(
            Tracker::new()
                .process(&noname, &refs(&places), Timestamp::from_millis(6))
                .skipped,
            Some(Skip::Unusable)
        );
    }

    #[test]
    fn a_message_covering_no_watched_place_writes_nothing_and_keeps_no_state() {
        let cap = fixture(EARLY);
        let far = [place("far", 0.0, 0.0)];
        let mut t = Tracker::new();
        let out = t.process(&cap, &refs(&far), Timestamp::from_millis(1));
        assert!(out.events.is_empty() && out.skipped.is_none());
        assert_eq!(t.tracked_alerts(), 0);
    }

    #[test]
    fn event_names_are_cleaned_to_what_can_be_stored() {
        assert_eq!(event_name("winter storm").unwrap().as_str(), "winter storm");
        assert_eq!(
            event_name("  wind <b>warning</b>  ").unwrap().as_str(),
            "wind bwarning/b"
        );
        assert_eq!(event_name("météo").unwrap().as_str(), "météo");
        assert!(event_name("").is_none() && event_name("!!!").is_none());
        assert_eq!(event_name(&"x".repeat(200)).unwrap().as_str().len(), 80);
    }

    #[test]
    fn the_duplicate_memory_is_bounded() {
        let mut t = Tracker::new();
        for i in 0..(SEEN_LIMIT + 50) {
            t.remember(&format!("id{i}"));
        }
        assert_eq!(t.seen.len(), SEEN_LIMIT);
        assert!(!t.seen.contains("id0") && t.seen.contains(&format!("id{}", SEEN_LIMIT + 49)));
    }
}
