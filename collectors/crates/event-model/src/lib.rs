//! Normalized event types. They have no field for raw text, handles, DIDs or IPs.
//!
//! The privacy rule (`docs/privacy.md`) is enforced by the types, not by care:
//!
//! - an event is made only of timestamps, numbers, enums and the validated codes in [`codes`];
//! - every code type has a strict shape (short, a small character set, usually no spaces) and a private inner
//!   string, so it can only be built through a checked constructor;
//! - there is no field for post text, a handle, a DID, a link, an IP address or a post id.
//!
//! The extractor is the only place that sees raw text. It returns these types and the raw text goes out of scope.
//! The writer crate depends on this crate only, so it cannot even name a raw post type.
//!
//! The field names match the Fluss tables in `schemas/fluss/` one to one. The test in `tests/schema.rs` reads
//! those files and fails when the two drift apart.

pub mod codes;
mod events;
mod time;

pub use events::{
    AlertEvent, AlertLatest, Certainty, MsgType, ObservationEvent, PostEvent, QuakeEvent, Severity,
    Urgency,
};
pub use time::Timestamp;
