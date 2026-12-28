//! Normalized event types. They have no field for raw text, handles, DIDs or IPs.
//!
//! The privacy rule (`docs/privacy.md`) is enforced by the types, not by care:
//!
//! - an event is made only of timestamps, numbers, enums and the validated codes in [`codes`];
//! - every code type has a strict shape (short, a small character set, usually no spaces) and a private inner
//!   string, so it can only be built through a checked constructor;
//! - there is no field for post text, a handle, a DID, a link, an IP address or a post id, except the post text of
//!   the City voices events in [`city`].
//!
//! The writer crate depends on this crate only, so post text reaches it only through [`city`].
//!
//! The field names match the Fluss tables in `schemas/fluss/` one to one. The test in `tests/schema.rs` reads
//! those files and fails when the two drift apart.

pub mod city;
pub mod codes;
mod events;
mod time;

pub use city::{BskyAccountDelete, BskyPost, BskyPostDelete};
pub use events::{
    AlertEvent, AlertLatest, Certainty, MsgType, ObservationEvent, QuakeEvent, Severity, Urgency,
};
pub use time::Timestamp;
