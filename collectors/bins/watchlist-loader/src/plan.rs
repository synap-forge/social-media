//! What the loader does, independent of Fluss: compare the places of the file with the table, write what differs,
//! and (on request) remove what the file no longer lists.

use std::collections::BTreeSet;
use std::fmt;
use watchlist::Place;

/// One row of the `watchlist` table, in the order of `schemas/fluss/pk/watchlist.sql`.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub place_id: String,
    pub name: String,
    pub country_code: String,
    pub admin_area: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: Option<String>,
    pub population: Option<i64>,
    pub geonames_id: Option<i64>,
}

impl From<&Place> for Row {
    fn from(p: &Place) -> Self {
        Row {
            place_id: p.id.as_str().to_string(),
            name: p.name.clone(),
            country_code: p.country.clone(),
            admin_area: p.admin_area.clone(),
            latitude: p.latitude,
            longitude: p.longitude,
            timezone: p.timezone.clone(),
            population: p.population.and_then(|v| i64::try_from(v).ok()),
            geonames_id: p.geonames_id.and_then(|v| i64::try_from(v).ok()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TargetError(pub String);

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TargetError {}

/// The table. The real one is `FlussTarget`; `FakeTarget` is for tests.
pub trait Target {
    /// The stored row for a place, if there is one.
    async fn get(&mut self, place_id: &str) -> Result<Option<Row>, TargetError>;
    /// Upserts a row. It is durable after `flush`.
    async fn put(&mut self, row: &Row) -> Result<(), TargetError>;
    /// Deletes a row by its place id. It is durable after `flush`.
    async fn remove(&mut self, place_id: &str) -> Result<(), TargetError>;
    async fn flush(&mut self) -> Result<(), TargetError>;
    /// The place ids that are in the table now.
    async fn known_ids(&mut self) -> Result<BTreeSet<String>, TargetError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Remove rows of places that are no longer in the file.
    pub prune: bool,
    /// Count what would change, write nothing.
    pub dry_run: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
}

impl Report {
    pub fn changed(&self) -> usize {
        self.created + self.updated + self.removed
    }
}

#[derive(Debug)]
pub enum SyncError {
    /// An empty file with `--prune` would empty the table; that is almost certainly a mistake.
    RefusingToPruneEverything,
    Target(TargetError),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::RefusingToPruneEverything => {
                f.write_str("the place list is empty; refusing to remove every row")
            }
            SyncError::Target(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SyncError {}

impl From<TargetError> for SyncError {
    fn from(e: TargetError) -> Self {
        SyncError::Target(e)
    }
}

/// Brings the table in line with `places`. Running it again changes nothing.
pub async fn sync<T: Target>(
    places: &[Row],
    target: &mut T,
    options: Options,
) -> Result<Report, SyncError> {
    if options.prune && places.is_empty() {
        return Err(SyncError::RefusingToPruneEverything);
    }
    let mut report = Report::default();
    for row in places {
        match target.get(&row.place_id).await? {
            Some(stored) if stored == *row => report.unchanged += 1,
            stored => {
                if stored.is_some() {
                    report.updated += 1;
                } else {
                    report.created += 1;
                }
                if !options.dry_run {
                    target.put(row).await?;
                }
            }
        }
    }
    if options.prune {
        let wanted: BTreeSet<&str> = places.iter().map(|r| r.place_id.as_str()).collect();
        for id in target.known_ids().await? {
            if !wanted.contains(id.as_str()) {
                report.removed += 1;
                if !options.dry_run {
                    target.remove(&id).await?;
                }
            }
        }
    }
    if !options.dry_run && report.changed() > 0 {
        target.flush().await?;
    }
    Ok(report)
}

/// A table in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct FakeTarget {
    pub rows: std::collections::BTreeMap<String, Row>,
    pub writes: usize,
    pub flushes: usize,
    pub fail_puts: bool,
}

#[cfg(test)]
impl Target for FakeTarget {
    async fn get(&mut self, place_id: &str) -> Result<Option<Row>, TargetError> {
        Ok(self.rows.get(place_id).cloned())
    }
    async fn put(&mut self, row: &Row) -> Result<(), TargetError> {
        if self.fail_puts {
            return Err(TargetError("put failed".into()));
        }
        self.writes += 1;
        self.rows.insert(row.place_id.clone(), row.clone());
        Ok(())
    }
    async fn remove(&mut self, place_id: &str) -> Result<(), TargetError> {
        self.writes += 1;
        self.rows.remove(place_id);
        Ok(())
    }
    async fn flush(&mut self) -> Result<(), TargetError> {
        self.flushes += 1;
        Ok(())
    }
    async fn known_ids(&mut self) -> Result<BTreeSet<String>, TargetError> {
        Ok(self.rows.keys().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, name: &str) -> Row {
        Row {
            place_id: id.into(),
            name: name.into(),
            country_code: "CA".into(),
            admin_area: Some("NS".into()),
            latitude: 44.6,
            longitude: -63.6,
            timezone: Some("America/Halifax".into()),
            population: Some(439_819),
            geonames_id: Some(6_324_729),
        }
    }

    #[tokio::test]
    async fn an_empty_table_gets_every_place() {
        let mut t = FakeTarget::default();
        let r = sync(&[row("1", "A"), row("2", "B")], &mut t, Options::default())
            .await
            .unwrap();
        assert_eq!(
            r,
            Report {
                created: 2,
                ..Default::default()
            }
        );
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.flushes, 1);
    }

    #[tokio::test]
    async fn a_second_run_writes_nothing() {
        let mut t = FakeTarget::default();
        let places = [row("1", "A"), row("2", "B")];
        sync(&places, &mut t, Options::default()).await.unwrap();
        let writes = t.writes;
        let r = sync(&places, &mut t, Options::default()).await.unwrap();
        assert_eq!(
            r,
            Report {
                unchanged: 2,
                ..Default::default()
            }
        );
        assert_eq!(t.writes, writes, "nothing was written the second time");
        assert_eq!(t.flushes, 1, "and nothing was flushed");
    }

    #[tokio::test]
    async fn a_changed_place_is_updated_and_the_others_are_left_alone() {
        let mut t = FakeTarget::default();
        sync(&[row("1", "A"), row("2", "B")], &mut t, Options::default())
            .await
            .unwrap();
        let r = sync(
            &[row("1", "A renamed"), row("2", "B")],
            &mut t,
            Options::default(),
        )
        .await
        .unwrap();
        assert_eq!((r.updated, r.unchanged, r.created), (1, 1, 0));
        assert_eq!(t.rows["1"].name, "A renamed");
    }

    #[tokio::test]
    async fn a_removed_place_stays_until_prune_is_asked_for() {
        let mut t = FakeTarget::default();
        sync(&[row("1", "A"), row("2", "B")], &mut t, Options::default())
            .await
            .unwrap();
        let r = sync(&[row("1", "A")], &mut t, Options::default())
            .await
            .unwrap();
        assert_eq!(r.removed, 0);
        assert!(t.rows.contains_key("2"));

        let r = sync(
            &[row("1", "A")],
            &mut t,
            Options {
                prune: true,
                dry_run: false,
            },
        )
        .await
        .unwrap();
        assert_eq!(r.removed, 1);
        assert!(!t.rows.contains_key("2"));
        assert!(t.rows.contains_key("1"));
    }

    #[tokio::test]
    async fn a_dry_run_counts_and_writes_nothing() {
        let mut t = FakeTarget::default();
        sync(&[row("9", "Old")], &mut t, Options::default())
            .await
            .unwrap();
        let writes = t.writes;
        let r = sync(
            &[row("1", "A")],
            &mut t,
            Options {
                prune: true,
                dry_run: true,
            },
        )
        .await
        .unwrap();
        assert_eq!((r.created, r.removed), (1, 1));
        assert_eq!(t.writes, writes);
        assert!(t.rows.contains_key("9") && !t.rows.contains_key("1"));
    }

    #[tokio::test]
    async fn an_empty_list_with_prune_is_refused() {
        let mut t = FakeTarget::default();
        sync(&[row("1", "A")], &mut t, Options::default())
            .await
            .unwrap();
        let e = sync(
            &[],
            &mut t,
            Options {
                prune: true,
                dry_run: false,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(e, SyncError::RefusingToPruneEverything));
        assert!(t.rows.contains_key("1"), "the table is untouched");
    }

    #[tokio::test]
    async fn a_failing_write_is_an_error_not_a_silent_skip() {
        let mut t = FakeTarget {
            fail_puts: true,
            ..Default::default()
        };
        let e = sync(&[row("1", "A")], &mut t, Options::default())
            .await
            .unwrap_err();
        assert!(matches!(e, SyncError::Target(_)));
        assert_eq!(t.flushes, 0);
    }
}
