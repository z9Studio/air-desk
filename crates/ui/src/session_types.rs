use std::path::PathBuf;

/// Event emitted by [`crate::remote_session::RemoteSessionView`] to its parent workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionViewEvent {
    EndRequested,
}

/// Transfer entry tracked for the dual-pane `Active Transfers` card.
#[derive(Debug, Clone)]
pub struct TransferItem {
    pub file_name: String,
    pub direction: &'static str,
    pub status: String,
    pub local_path: Option<PathBuf>,
    pub completed: bool,
}
