use std::future::Future;
use std::sync::Arc;

use tokio::runtime::{Handle, Runtime};

/// Shared multi-threaded Tokio runtime for QUIC networking, capture, and SQLite work.
#[derive(Debug, Clone)]
pub struct AsyncRuntime {
    runtime: Arc<Runtime>,
}

impl AsyncRuntime {
    /// Builds a new multi-threaded Tokio runtime.
    pub fn new() -> Result<Self, anyhow::Error> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("vexel-worker")
            .build()?;
        Ok(Self {
            runtime: Arc::new(runtime),
        })
    }

    /// Returns a handle to the underlying Tokio runtime.
    #[must_use]
    pub fn handle(&self) -> Handle {
        self.runtime.handle().clone()
    }

    /// Spawns a future onto the background Tokio runtime.
    pub fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.runtime.spawn(fut);
    }

    /// Runs a blocking closure on Tokio's dedicated blocking thread pool.
    pub fn spawn_blocking<F>(&self, work: F)
    where
        F: FnOnce() + Send + 'static,
    {
        self.runtime.spawn_blocking(work);
    }
}
