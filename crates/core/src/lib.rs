//! Pure domain models, settings, and typed errors for Vexel (zero UI or I/O dependencies).

pub mod error;
pub mod models;
pub mod search;
pub mod settings;
pub mod time;
pub mod wol;

pub use error::CoreError;
pub use models::{ConnectionTransport, DiscoveredPeer, NewPeer, PeerRecord, SessionMetrics};
pub use search::fuzzy_filter;
pub use settings::{ThemePreference, VexelConfig, WindowGeometry};
pub use time::{format_unix_timestamp, format_utc_timestamp};
pub use wol::{format_mac, magic_packet, parse_mac, send_wake_on_lan};
