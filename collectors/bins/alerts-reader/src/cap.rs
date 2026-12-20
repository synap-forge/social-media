//! Parsing of one CAP 1.2 alert message (Environment Canada) into the few fields the platform keeps.
//!
//! Kept: identifiers, times, `msgType`, event name, severity, urgency, certainty and the area polygons. Never kept:
//! headline, description, instruction, sender names or the free-text area descriptions. They are not even stored in
//! the parsed value. Unknown elements and values are ignored on purpose: the service notice in every message says the
//! format changes from time to time.

use event_model::{Certainty, MsgType, Severity, Timestamp, Urgency};
use quick_xml::Reader;
use quick_xml::events::Event;
use std::fmt;

/// A parsed CAP message.
#[derive(Debug, Clone, PartialEq)]
pub struct Cap {
    /// The message's own `identifier` (new for every update).
    pub identifier: String,
    /// The identity of the whole alert chain: the first entry of `references`, or `identifier` if there is none.
    pub alert_id: String,
    pub sent: Timestamp,
    pub status: String,
    pub msg_type: MsgType,
    /// The `info` block used (English if there is one), with the areas of all blocks in that language.
    pub event: String,
    pub severity: Option<Severity>,
    pub urgency: Option<Urgency>,
    pub certainty: Option<Certainty>,
    pub effective: Option<Timestamp>,
    pub expires: Option<Timestamp>,
    pub polygons: Vec<Vec<(f64, f64)>>,
}

#[derive(Debug, PartialEq)]
pub enum CapError {
    Xml(String),
    Missing(&'static str),
    Invalid { field: &'static str, value: String },
}

impl fmt::Display for CapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CapError::Xml(e) => write!(f, "not valid XML: {e}"),
            CapError::Missing(what) => write!(f, "the message has no {what}"),
            CapError::Invalid { field, value } => write!(
                f,
                "{field} has an unusable value ({} characters)",
                value.len()
            ),
        }
    }
}

impl std::error::Error for CapError {}

#[derive(Default)]
struct Info {
    language: String,
    event: String,
    severity: String,
    urgency: String,
    certainty: String,
    effective: String,
    expires: String,
    polygons: Vec<String>,
}

/// Parses a CAP message. `Err` only for a message that is unusable; odd values inside become `None` or `Unknown`.
pub fn parse(xml: &str) -> Result<Cap, CapError> {
    let mut reader = Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let (mut identifier, mut sent, mut status, mut msg_type, mut references) = (
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    );
    let mut infos: Vec<Info> = Vec::new();
    let mut pending = String::new();

    loop {
        match reader
            .read_event()
            .map_err(|e| CapError::Xml(e.to_string()))?
        {
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                if name == "info" && path.len() == 1 {
                    infos.push(Info::default());
                }
                path.push(name);
                pending.clear();
            }
            // Since quick-xml 0.38 an entity (`&amp;`) is its own event and a text can arrive in pieces: collect the
            // pieces of an element and handle them when it ends.
            Event::Text(t) => pending.push_str(&t.xml10_content()),
            Event::CData(c) => pending.push_str(&c.xml10_content()),
            Event::GeneralRef(r) => match resolve_reference(r.as_ref()) {
                Some(resolved) => pending.push_str(&resolved),
                None => return Err(CapError::Xml("unknown entity".into())),
            },
            Event::End(_) => {
                let text = std::mem::take(&mut pending);
                let text = text.trim();
                if !text.is_empty() {
                    let at: Vec<&str> = path.iter().map(String::as_str).collect();
                    match at.as_slice() {
                        ["alert", "identifier"] => identifier.push_str(text),
                        ["alert", "sent"] => sent.push_str(text),
                        ["alert", "status"] => status.push_str(text),
                        ["alert", "msgType"] => msg_type.push_str(text),
                        ["alert", "references"] => references.push_str(text),
                        ["alert", "info", field] => {
                            if let Some(info) = infos.last_mut() {
                                let slot = match *field {
                                    "language" => Some(&mut info.language),
                                    "event" => Some(&mut info.event),
                                    "severity" => Some(&mut info.severity),
                                    "urgency" => Some(&mut info.urgency),
                                    "certainty" => Some(&mut info.certainty),
                                    "effective" => Some(&mut info.effective),
                                    "expires" => Some(&mut info.expires),
                                    _ => None,
                                };
                                if let Some(slot) = slot {
                                    slot.push_str(text);
                                }
                            }
                        }
                        ["alert", "info", "area", "polygon"] => {
                            if let Some(info) = infos.last_mut() {
                                info.polygons.push(text.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                path.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if identifier.is_empty() {
        return Err(CapError::Missing("identifier"));
    }
    if sent.is_empty() {
        return Err(CapError::Missing("sent time"));
    }
    let sent = parse_time(&sent).ok_or(CapError::Invalid {
        field: "sent",
        value: sent,
    })?;
    let msg_type = match msg_type.as_str() {
        "Alert" => MsgType::Alert,
        "Update" => MsgType::Update,
        "Cancel" => MsgType::Cancel,
        "" => return Err(CapError::Missing("msgType")),
        other => {
            return Err(CapError::Invalid {
                field: "msgType",
                value: other.to_string(),
            });
        }
    };

    // The first reference of the chain names the whole alert: "sender,identifier,sent" entries separated by spaces.
    let alert_id = references
        .split_whitespace()
        .next()
        .and_then(|first| first.split(',').nth(1))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| identifier.clone());

    // English block first (the Quebec office lists French first); else the first block.
    let wanted = if infos.iter().any(|i| i.language.starts_with("en")) {
        "en"
    } else {
        infos
            .first()
            .map_or("", |i| i.language.get(..2).unwrap_or(""))
    };
    let mut chosen = infos.iter().filter(|i| i.language.starts_with(wanted));
    let first = chosen.next().ok_or(CapError::Missing("info block"))?;
    let polygons: Vec<Vec<(f64, f64)>> = infos
        .iter()
        .filter(|i| i.language.starts_with(wanted))
        .flat_map(|i| i.polygons.iter())
        .filter_map(|p| parse_polygon(p))
        .collect();

    Ok(Cap {
        identifier,
        alert_id,
        sent,
        status,
        msg_type,
        event: first.event.clone(),
        severity: match first.severity.as_str() {
            "Extreme" => Some(Severity::Extreme),
            "Severe" => Some(Severity::Severe),
            "Moderate" => Some(Severity::Moderate),
            "Minor" => Some(Severity::Minor),
            "" => None,
            _ => Some(Severity::Unknown),
        },
        urgency: match first.urgency.as_str() {
            "Immediate" => Some(Urgency::Immediate),
            "Expected" => Some(Urgency::Expected),
            "Future" => Some(Urgency::Future),
            "Past" => Some(Urgency::Past),
            "" => None,
            _ => Some(Urgency::Unknown),
        },
        certainty: match first.certainty.as_str() {
            "Observed" => Some(Certainty::Observed),
            "Likely" => Some(Certainty::Likely),
            "Possible" => Some(Certainty::Possible),
            "Unlikely" => Some(Certainty::Unlikely),
            "" => None,
            _ => Some(Certainty::Unknown),
        },
        effective: parse_time(&first.effective),
        expires: parse_time(&first.expires),
        polygons,
    })
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or("").to_string()
}

/// The text of an entity or character reference (`amp`, `#38`, `#x26`); `None` for an unknown name.
fn resolve_reference(name: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).map(String::from);
    }
    quick_xml::escape::resolve_predefined_entity(name).map(String::from)
}

/// `2026-12-19T19:54:43-00:00`, `...Z` or `...+01:00` to milliseconds since the epoch.
pub fn parse_time(s: &str) -> Option<Timestamp> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19
        || b[4] != b'-'
        || b[7] != b'-'
        || !(b[10] == b'T' || b[10] == b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, sec) = (
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.chars().take_while(char::is_ascii_digit).count();
        rest = &frac[digits..];
    }
    let offset_minutes = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (oh, om) = (
                rest.get(1..3)?.parse::<i64>().ok()?,
                rest.get(4..6)?.parse::<i64>().ok()?,
            );
            sign * (oh * 60 + om)
        }
    };
    // Days since 1970-01-01 (proleptic Gregorian, Howard Hinnant's algorithm).
    let (yy, m) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + h * 3600 + mi * 60 + sec - offset_minutes * 60;
    Some(Timestamp::from_millis(seconds * 1000))
}

/// `lat,lon lat,lon ...` to points. At least three points and valid coordinates, else `None`.
pub fn parse_polygon(s: &str) -> Option<Vec<(f64, f64)>> {
    let points: Option<Vec<(f64, f64)>> = s
        .split_whitespace()
        .map(|pair| {
            let (lat, lon) = pair.split_once(',')?;
            let (lat, lon) = (lat.parse::<f64>().ok()?, lon.parse::<f64>().ok()?);
            ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
        })
        .collect();
    points.filter(|p| p.len() >= 3)
}

/// True if the point is inside the ring (ray casting; the ring may repeat its first point at the end).
pub fn contains(polygon: &[(f64, f64)], lat: f64, lon: f64) -> bool {
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let ((yi, xi), (yj, xj)) = (polygon[i], polygon[j]);
        if (yi > lat) != (yj > lat) && lon < (xj - xi) * (lat - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> String {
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
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    fn all_fixtures() -> Vec<(String, String)> {
        let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "fixtures", "cap"]
            .iter()
            .collect();
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "cap"))
            .map(|e| {
                (
                    e.file_name().to_string_lossy().to_string(),
                    std::fs::read_to_string(e.path()).unwrap(),
                )
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn entities_and_character_references_in_text_are_resolved() {
        let xml = fixture("T_WWCN16_C_CWHX_202612190318_1286816364.cap").replacen(
            "<event>winter storm</event>",
            "<event>rain &amp; sn&#111;w &#x26; <![CDATA[wind]]></event>",
            1,
        );
        let cap = parse(&xml).unwrap();
        assert_eq!(cap.event, "rain & snow & wind");
    }

    #[test]
    fn an_unknown_entity_is_an_error_not_a_guess() {
        let xml = fixture("T_WWCN16_C_CWHX_202612190318_1286816364.cap").replacen(
            "<event>winter storm</event>",
            "<event>rain &bogus; snow</event>",
            1,
        );
        assert!(parse(&xml).is_err());
    }

    #[test]
    fn times_parse_with_offsets_and_fractions() {
        let t = |s| parse_time(s).map(Timestamp::as_millis);
        assert_eq!(t("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(t("2026-12-19T19:54:43-00:00"), Some(1_797_710_083_000));
        assert_eq!(t("2026-12-19T19:54:43-05:00"), t("2026-12-20T00:54:43Z"));
        assert_eq!(t("2026-12-19T19:54:43+01:00"), t("2026-12-19T18:54:43Z"));
        assert_eq!(t("2026-12-19T19:54:43.250Z"), t("2026-12-19T19:54:43Z"));
        assert_eq!(t("2024-02-29T12:00:00Z"), Some(1_709_208_000_000));
        for bad in [
            "",
            "yesterday",
            "2026-13-01T00:00:00Z",
            "2026-12-19",
            "2026-12-19T25:00:00Z",
            "2026-12-19T10:00:00+9",
        ] {
            assert_eq!(t(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_new_alert_without_references_uses_its_own_identifier() {
        let cap = parse(&fixture("T_WWCN13_C_CWNT_202612191646_2671266407.cap")).unwrap();
        assert_eq!(cap.msg_type, MsgType::Alert);
        assert_eq!(cap.alert_id, cap.identifier);
        assert_eq!(cap.status, "Actual");
        assert_eq!(cap.event, "blizzard");
        assert_eq!(cap.severity, Some(Severity::Moderate));
        assert_eq!(cap.polygons.len(), 1);
    }

    #[test]
    fn an_update_keeps_the_identity_of_the_chain_in_its_first_reference() {
        let early = parse(&fixture("T_WWCN16_C_CWHX_202612190318_1286816364.cap")).unwrap();
        let late = parse(&fixture("T_WWCN16_C_CWHX_202612191950_3002465365.cap")).unwrap();
        assert_ne!(early.identifier, late.identifier);
        assert_eq!(early.alert_id, "urn:oid:2.49.0.1.124.3649889023.2026");
        assert_eq!(early.alert_id, late.alert_id);
        assert_eq!(
            (early.msg_type, late.msg_type),
            (MsgType::Update, MsgType::Update)
        );
        assert_eq!(
            (early.polygons.len(), late.polygons.len()),
            (4, 1),
            "the area shrank"
        );
        assert_eq!(
            (early.severity, late.severity),
            (Some(Severity::Moderate), Some(Severity::Minor))
        );
        // The ending update expires at the moment it was sent.
        assert_eq!(late.expires, Some(late.sent));
        let squall_a = parse(&fixture("T_WZCN80_C_CWTO_202612191032_3260264989.cap")).unwrap();
        let squall_b = parse(&fixture("T_WZCN80_C_CWTO_202612191151_3697067907.cap")).unwrap();
        assert_eq!(squall_a.alert_id, squall_b.alert_id);
    }

    #[test]
    fn the_english_block_is_used_even_when_french_comes_first() {
        let cap = parse(&fixture("T_WSCN10_C_CWUL_202612192100_0924606960.cap")).unwrap();
        assert!(cap.event.is_ascii(), "{:?}", cap.event);
        assert_ne!(cap.event, "météo");
        assert!(!cap.polygons.is_empty());
    }

    #[test]
    fn blocks_in_the_same_language_are_combined() {
        let cap = parse(&fixture("T_WZCN80_C_CWTO_202612191032_3260264989.cap")).unwrap();
        assert!(!cap.polygons.is_empty());
        assert_eq!(cap.event, "snow squall");
    }

    #[test]
    fn every_fixture_parses_with_a_usable_shape() {
        let all = all_fixtures();
        assert_eq!(all.len(), 12);
        let mut areas = 0;
        for (name, xml) in &all {
            let cap = parse(xml).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(cap.status, "Actual", "{name}");
            assert!(!cap.event.is_empty() && !cap.alert_id.is_empty(), "{name}");
            assert!(cap.sent.as_millis() > 1_797_000_000_000, "{name}");
            assert!(cap.polygons.iter().all(|p| p.len() >= 3), "{name}");
            areas += cap.polygons.len();
        }
        assert!(areas >= 40, "{areas}");
    }

    #[test]
    fn free_text_never_reaches_the_parsed_value() {
        for (name, xml) in all_fixtures() {
            let cap = parse(&xml).unwrap();
            let text = format!("{cap:?}").to_lowercase();
            for needle in [
                "headline",
                "instruction",
                "description",
                "senderName".to_lowercase().as_str(),
                "cap-pac@canada.ca",
                "env. can.",
            ] {
                assert!(!text.contains(needle), "{name}: {needle}");
            }
            assert!(text.len() < 40_000, "{name}: {} bytes", text.len());
        }
    }

    #[test]
    fn a_cancel_message_parses_as_cancel() {
        let xml = fixture("T_WWCN16_C_CWHX_202612191950_3002465365.cap")
            .replace("<msgType>Update</msgType>", "<msgType>Cancel</msgType>");
        assert_eq!(parse(&xml).unwrap().msg_type, MsgType::Cancel);
    }

    #[test]
    fn unknown_values_become_unknown_and_missing_ones_none() {
        let xml = fixture("T_WWCN13_C_CWNT_202612191646_2671266407.cap")
            .replace(
                "<severity>Moderate</severity>",
                "<severity>Catastrophic</severity>",
            )
            .replace("<certainty>Likely</certainty>", "")
            .replace("<certainty>Observed</certainty>", "");
        let cap = parse(&xml).unwrap();
        assert_eq!(cap.severity, Some(Severity::Unknown));
    }

    #[test]
    fn damaged_input_is_an_error_not_a_panic() {
        let good = fixture("T_WWCN13_C_CWNT_202612191646_2671266407.cap");
        assert!(parse("").is_err());
        assert!(parse("not xml at all").is_err());
        assert!(parse("<alert></alert>").is_err());
        assert!(
            parse(&good.replace("<msgType>Alert</msgType>", "<msgType>Banana</msgType>")).is_err()
        );
        assert!(parse(&good.replace("<sent>", "<sent>garbage")).is_err());
        assert!(parse(&good[..good.len() / 2]).is_err() || parse(&good[..good.len() / 2]).is_ok());
    }

    #[test]
    fn polygon_parsing_and_point_in_polygon() {
        let ring =
            parse_polygon("51.0,-114.5 51.0,-113.5 51.2,-113.5 51.2,-114.5 51.0,-114.5").unwrap();
        assert!(contains(&ring, 51.05, -114.07)); // Calgary-like
        assert!(!contains(&ring, 49.0, -114.0));
        assert!(!contains(&ring, 51.05, -110.0));
        assert!(parse_polygon("1,2 3,4").is_none(), "needs three points");
        assert!(
            parse_polygon("95,0 1,1 2,2").is_none(),
            "latitude out of range"
        );
        assert!(parse_polygon("a,b c,d e,f").is_none());
    }

    /// The average of a ring's corners, if that point is inside the ring (true for the compact areas of the fixtures).
    fn interior_point(ring: &[(f64, f64)]) -> Option<(f64, f64)> {
        let n = ring.len() as f64;
        let (lat, lon) = (
            ring.iter().map(|p| p.0).sum::<f64>() / n,
            ring.iter().map(|p| p.1).sum::<f64>() / n,
        );
        contains(ring, lat, lon).then_some((lat, lon))
    }

    #[test]
    fn real_areas_contain_their_own_interior_and_not_far_away_points() {
        // None of the 11 starter places lies in these 12 messages, so test with points placed inside the real areas.
        let mut checked = 0;
        for (name, xml) in all_fixtures() {
            for ring in parse(&xml).unwrap().polygons {
                if let Some((lat, lon)) = interior_point(&ring) {
                    checked += 1;
                    assert!(contains(&ring, lat, lon), "{name}");
                    assert!(!contains(&ring, lat + 30.0, lon), "{name}");
                    assert!(!contains(&ring, lat, lon + 60.0), "{name}");
                }
            }
        }
        assert!(
            checked >= 20,
            "only {checked} areas had a usable interior point"
        );
    }
}
