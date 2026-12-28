//! The only crate that talks to Fluss.
//!
//! Collectors hand it normalized events ([`Record`]); it maps them to table rows, batches them and writes them.
//!
//! - [`Writer::try_send`] never blocks and never grows memory: the buffer has a fixed size, and when it is full the
//!   newest record is dropped and counted ([`Metrics::dropped`]). A slow or missing Fluss slows nothing down.
//! - A background task writes batches (by size, or after one flush interval at the latest) through a [`Sink`]. A failed
//!   batch is retried with a growing delay and the sink reconnects, so a tablet-server restart is a pause, not a loss.
//! - Delivery is at least once: a retried batch can write some rows twice, which window counts tolerate.
//! - [`Record`] only holds the types of `event-model`. Post text comes through the City voices events alone.

mod record;
mod sink;
mod writer;

pub use record::{Record, Table};
pub use sink::{FakeSink, FlussSink, Sink, SinkError};
pub use writer::{Config, Metrics, MetricsReader, MetricsSnapshot, Writer};
