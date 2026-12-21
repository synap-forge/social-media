//! The `watchlist` table of one Fluss database, through `fluss-rs`.

use crate::plan::{Row, Target, TargetError};
use fluss::client::{FlussConnection, Lookuper, UpsertWriter};
use fluss::config::Config;
use fluss::metadata::TablePath;
use fluss::record::ChangeType;
use fluss::row::{Datum, GenericRow, InternalRow};
use fluss::rpc::message::OffsetSpec;
use std::collections::BTreeSet;
use std::fmt::Display;
use std::time::{Duration, Instant};

const TABLE: &str = "watchlist";
const COLUMNS: usize = 9;

pub struct FlussTarget {
    connection: FlussConnection,
    path: TablePath,
    writer: UpsertWriter,
    lookuper: Lookuper,
    timeout: Duration,
}

fn err(what: &str, e: impl Display) -> TargetError {
    TargetError(format!("{what}: {e}"))
}

fn opt_string(v: &Option<String>) -> Datum<'static> {
    v.clone().map_or(Datum::Null, Datum::from)
}

fn opt_long(v: Option<i64>) -> Datum<'static> {
    v.map_or(Datum::Null, Datum::Int64)
}

fn to_row(row: &Row) -> GenericRow<'static> {
    let mut out = GenericRow::new(COLUMNS);
    out.set_field(0, Datum::from(row.place_id.clone()));
    out.set_field(1, Datum::from(row.name.clone()));
    out.set_field(2, Datum::from(row.country_code.clone()));
    out.set_field(3, opt_string(&row.admin_area));
    out.set_field(4, Datum::from(row.latitude));
    out.set_field(5, Datum::from(row.longitude));
    out.set_field(6, opt_string(&row.timezone));
    out.set_field(7, opt_long(row.population));
    out.set_field(8, opt_long(row.geonames_id));
    out
}

fn text(row: &dyn InternalRow, pos: usize) -> Result<Option<String>, TargetError> {
    if row.is_null_at(pos).map_err(|e| err("read", e))? {
        return Ok(None);
    }
    Ok(Some(
        row.get_string(pos).map_err(|e| err("read", e))?.to_string(),
    ))
}

fn long(row: &dyn InternalRow, pos: usize) -> Result<Option<i64>, TargetError> {
    if row.is_null_at(pos).map_err(|e| err("read", e))? {
        return Ok(None);
    }
    Ok(Some(row.get_long(pos).map_err(|e| err("read", e))?))
}

fn from_row(row: &dyn InternalRow) -> Result<Row, TargetError> {
    let required =
        |pos| text(row, pos)?.ok_or_else(|| TargetError(format!("column {pos} is null")));
    Ok(Row {
        place_id: required(0)?,
        name: required(1)?,
        country_code: required(2)?,
        admin_area: text(row, 3)?,
        latitude: row.get_double(4).map_err(|e| err("read", e))?,
        longitude: row.get_double(5).map_err(|e| err("read", e))?,
        timezone: text(row, 6)?,
        population: long(row, 7)?,
        geonames_id: long(row, 8)?,
    })
}

impl FlussTarget {
    pub async fn connect(
        bootstrap_servers: &str,
        database: &str,
        timeout: Duration,
    ) -> Result<Self, TargetError> {
        let config = Config {
            bootstrap_servers: bootstrap_servers.to_string(),
            ..Default::default()
        };
        let connection = tokio::time::timeout(timeout, FlussConnection::new(config))
            .await
            .map_err(|_| TargetError("connecting to Fluss timed out".into()))?
            .map_err(|e| err("connecting to Fluss", e))?;
        let path = TablePath::new(database, TABLE);
        let table = connection
            .get_table(&path)
            .await
            .map_err(|e| err("table watchlist", e))?;
        let writer = table
            .new_upsert()
            .and_then(|u| u.create_writer())
            .map_err(|e| err("upsert writer", e))?;
        let lookuper = table
            .new_lookup()
            .and_then(|l| l.create_lookuper())
            .map_err(|e| err("lookup", e))?;
        drop(table);
        Ok(Self {
            connection,
            path,
            writer,
            lookuper,
            timeout,
        })
    }
}

impl Target for FlussTarget {
    async fn get(&mut self, place_id: &str) -> Result<Option<Row>, TargetError> {
        let mut key = GenericRow::new(COLUMNS);
        key.set_field(0, Datum::from(place_id.to_string()));
        let found = tokio::time::timeout(self.timeout, self.lookuper.lookup(&key))
            .await
            .map_err(|_| TargetError("lookup timed out".into()))?
            .map_err(|e| err("lookup", e))?;
        let stored = found.get_single_row().map_err(|e| err("lookup", e))?;
        stored.map(|r| from_row(&r)).transpose()
    }

    async fn put(&mut self, row: &Row) -> Result<(), TargetError> {
        self.writer
            .upsert(&to_row(row))
            .map(|_| ())
            .map_err(|e| err("upsert", e))
    }

    async fn remove(&mut self, place_id: &str) -> Result<(), TargetError> {
        let mut key = GenericRow::new(COLUMNS);
        key.set_field(0, Datum::from(place_id.to_string()));
        self.writer
            .delete(&key)
            .map(|_| ())
            .map_err(|e| err("delete", e))
    }

    async fn flush(&mut self) -> Result<(), TargetError> {
        tokio::time::timeout(self.timeout, self.writer.flush())
            .await
            .map_err(|_| TargetError("flush timed out".into()))?
            .map_err(|e| err("flush", e))
    }

    /// Replays the changelog of the table (one bucket) and keeps the keys that were inserted and not deleted.
    /// This reads the log, not the key-value snapshot, so it is not affected by the snapshot problem of #349.
    async fn known_ids(&mut self) -> Result<BTreeSet<String>, TargetError> {
        let admin = self.connection.get_admin().map_err(|e| err("admin", e))?;
        let start = *admin
            .list_offsets(&self.path, &[0], OffsetSpec::Earliest)
            .await
            .map_err(|e| err("offsets", e))?
            .get(&0)
            .ok_or_else(|| TargetError("no offset for bucket 0".into()))?;
        let end = *admin
            .list_offsets(&self.path, &[0], OffsetSpec::Latest)
            .await
            .map_err(|e| err("offsets", e))?
            .get(&0)
            .ok_or_else(|| TargetError("no offset for bucket 0".into()))?;
        let mut live = BTreeSet::new();
        if end <= start {
            return Ok(live);
        }
        let table = self
            .connection
            .get_table(&self.path)
            .await
            .map_err(|e| err("table watchlist", e))?;
        let scanner = table
            .new_scan()
            .create_log_scanner()
            .map_err(|e| err("scanner", e))?;
        scanner
            .subscribe(0, start)
            .await
            .map_err(|e| err("subscribe", e))?;
        let deadline = Instant::now() + self.timeout * 4;
        let mut next = start;
        while next < end {
            if Instant::now() > deadline {
                return Err(TargetError(
                    "reading the changelog timed out before it reached the end".into(),
                ));
            }
            let polled = scanner
                .poll(Duration::from_secs(5))
                .await
                .map_err(|e| err("poll", e))?;
            for record in polled {
                next = next.max(record.offset() + 1);
                let id = text(record.row(), 0)?
                    .ok_or_else(|| TargetError("a changelog row has no place id".into()))?;
                match record.change_type() {
                    ChangeType::Insert | ChangeType::UpdateAfter | ChangeType::AppendOnly => {
                        live.insert(id);
                    }
                    ChangeType::Delete => {
                        live.remove(&id);
                    }
                    ChangeType::UpdateBefore => {}
                }
            }
        }
        Ok(live)
    }
}
