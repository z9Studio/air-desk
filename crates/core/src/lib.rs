//! Pure domain models, settings, and typed errors for Vexel (zero UI or I/O dependencies).

pub mod error;
pub mod models;
pub mod search;
pub mod settings;
pub mod time;

pub use error::CoreError;
pub use models::{
    ConnectionTransport, DiscoveredPeer, FileTransferProgress, NewPeer, PeerRecord, SessionMetrics,
    TransferDirection,
};
pub use search::fuzzy_filter;
pub use settings::{ThemePreference, VexelConfig, WindowGeometry};
pub use time::{format_unix_timestamp, format_utc_timestamp};
