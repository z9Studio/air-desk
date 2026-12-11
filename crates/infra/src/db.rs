use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::Connection;
use vexel_core::{CoreError, NewPeer, PeerRecord};

/// Thread-safe SQLite database wrapper storing Vexel's peer address book and session history.
#[derive(Debug, Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens a file-backed SQLite database and runs pending migrations.
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| CoreError::Storage(format!("failed to create db dir: {err}")))?;
        }
        let conn = Connection::open(path)
            .map_err(|err| CoreError::Storage(format!("failed to open sqlite: {err}")))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            .map_err(|err| CoreError::Storage(format!("failed to configure sqlite: {err}")))?;
        Self::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Opens an isolated in-memory SQLite database and runs pending migrations.
    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()
            .map_err(|err| CoreError::Storage(format!("failed to open memory sqlite: {err}")))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|err| CoreError::Storage(format!("failed to configure sqlite: {err}")))?;
        Self::migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn migrate(conn: &Connection) -> Result<(), CoreError> {
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|err| CoreError::Storage(format!("failed to read user_version: {err}")))?;

        if version < 1 {
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS peers (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    peer_id TEXT NOT NULL UNIQUE,
                    alias TEXT NOT NULL,
                    endpoint TEXT NOT NULL DEFAULT '',
                    pinned INTEGER NOT NULL DEFAULT 0,
                    last_connected_at INTEGER NOT NULL DEFAULT (unixepoch())
                );
                PRAGMA user_version = 1;
                ",
            )
            .map_err(|err| CoreError::Storage(format!("migration v1 failed: {err}")))?;
        }
        if version < 2 {
            let _ = conn.execute(
                "ALTER TABLE peers ADD COLUMN mac_addr TEXT NOT NULL DEFAULT ''",
                [],
            );
            conn.execute_batch("PRAGMA user_version = 2;")
                .map_err(|err| CoreError::Storage(format!("migration v2 failed: {err}")))?;
        }

        Ok(())
    }

    /// Inserts or updates a peer in the address book.
    pub fn upsert_peer(&self, peer: &NewPeer) -> Result<PeerRecord, CoreError> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO peers (peer_id, alias, endpoint, mac_addr, last_connected_at)
             VALUES (?1, ?2, ?3, ?4, unixepoch())
             ON CONFLICT(peer_id) DO UPDATE SET
               alias = excluded.alias,
               endpoint = CASE WHEN excluded.endpoint != '' THEN excluded.endpoint ELSE peers.endpoint END,
               mac_addr = CASE WHEN excluded.mac_addr != '' THEN excluded.mac_addr ELSE peers.mac_addr END,
               last_connected_at = unixepoch()",
            rusqlite::params![peer.peer_id, peer.alias, peer.endpoint, peer.mac_addr],
        )
        .map_err(|err| CoreError::Storage(format!("failed to upsert peer: {err}")))?;

        conn.query_row(
            "SELECT id, peer_id, alias, endpoint, mac_addr, pinned, last_connected_at FROM peers WHERE peer_id = ?1",
            rusqlite::params![peer.peer_id],
            Self::map_peer,
        )
        .map_err(|err| CoreError::Storage(format!("failed to fetch peer: {err}")))
    }

    /// Lists all saved peers ordered by pinned first, then most recently connected.
    pub fn list_peers(&self) -> Result<Vec<PeerRecord>, CoreError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, peer_id, alias, endpoint, mac_addr, pinned, last_connected_at
                 FROM peers ORDER BY pinned DESC, last_connected_at DESC, id DESC",
            )
            .map_err(|err| CoreError::Storage(format!("failed to prepare peers query: {err}")))?;
        let rows = stmt
            .query_map([], Self::map_peer)
            .map_err(|err| CoreError::Storage(format!("failed to query peers: {err}")))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|err| CoreError::Storage(format!("failed to map peer row: {err}")))
    }

    /// Toggles the pinned status of a saved peer.
    pub fn toggle_pin(&self, id: i64) -> Result<PeerRecord, CoreError> {
        let conn = self.conn.lock();
        let updated = conn
            .execute(
                "UPDATE peers SET pinned = 1 - pinned WHERE id = ?1",
                rusqlite::params![id],
            )
            .map_err(|err| CoreError::Storage(format!("failed to toggle pin: {err}")))?;
        if updated == 0 {
            return Err(CoreError::NotFound(format!("peer {id}")));
        }
        conn.query_row(
            "SELECT id, peer_id, alias, endpoint, mac_addr, pinned, last_connected_at FROM peers WHERE id = ?1",
            rusqlite::params![id],
            Self::map_peer,
        )
        .map_err(|err| CoreError::Storage(format!("failed to fetch peer: {err}")))
    }

    /// Deletes a saved peer by database `id`.
    pub fn delete_peer(&self, id: i64) -> Result<(), CoreError> {
        let conn = self.conn.lock();
        let deleted = conn
            .execute("DELETE FROM peers WHERE id = ?1", rusqlite::params![id])
            .map_err(|err| CoreError::Storage(format!("failed to delete peer: {err}")))?;
        if deleted == 0 {
            return Err(CoreError::NotFound(format!("peer {id}")));
        }
        Ok(())
    }

    fn map_peer(row: &rusqlite::Row<'_>) -> rusqlite::Result<PeerRecord> {
        let pinned_int: i64 = row.get(5)?;
        Ok(PeerRecord {
            id: row.get(0)?,
            peer_id: row.get(1)?,
            alias: row.get(2)?,
            endpoint: row.get(3)?,
            mac_addr: row.get(4)?,
            pinned: pinned_int != 0,
            last_connected_at: row.get(6)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vexel_proto::NodeIdentity;

    #[test]
    fn test_peer_address_book_crud() {
        let db = Database::open_in_memory().expect("open in memory");
        let id = NodeIdentity::from_seed(&[9u8; 32]);
        let peer =
            NewPeer::try_new(id.peer_id().as_str(), "Workstation", "10.0.0.5:4242").expect("valid");
        let saved = db.upsert_peer(&peer).expect("upsert");
        assert!(!saved.pinned);

        let toggled = db.toggle_pin(saved.id).expect("pin");
        assert!(toggled.pinned);

        let list = db.list_peers().expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].alias, "Workstation");

        db.delete_peer(saved.id).expect("delete");
        assert_eq!(db.list_peers().expect("empty").len(), 0);
    }
}
