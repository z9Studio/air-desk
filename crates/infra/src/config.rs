use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vexel_core::{CoreError, VexelConfig};
use vexel_proto::{NodeIdentity, decode_hex, encode_hex, hash_password, random_bytes};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Manages reading and writing [`VexelConfig`] atomically as TOML on disk.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    /// Creates a new store pointing at `path`.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Returns the platform-standard configuration file path for `app_name`.
    #[must_use]
    pub fn default_config_path(app_name: &str) -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(app_name)
            .join("config.toml")
    }

    /// Loads config from disk, returning [`VexelConfig::default`] if the file does not exist.
    pub fn load(&self) -> Result<VexelConfig, CoreError> {
        if !self.path.exists() {
            return Ok(VexelConfig::default());
        }

        let raw = fs::read_to_string(&self.path)
            .map_err(|err| CoreError::Config(format!("failed to read config: {err}")))?;
        let mut cfg: VexelConfig = toml::from_str(&raw)
            .map_err(|err| CoreError::Config(format!("invalid config format: {err}")))?;
        cfg.window = cfg.window.clamped();
        cfg.target_fps = cfg.target_fps.clamp(5, 120);
        Ok(cfg)
    }

    /// Ensures `cfg` holds a persistent Ed25519 [`NodeIdentity`], generating and saving one if empty.
    pub fn ensure_identity(&self, cfg: &mut VexelConfig) -> Result<NodeIdentity, CoreError> {
        if !cfg.identity_seed_hex.trim().is_empty()
            && let Ok(id) = NodeIdentity::from_seed_hex(&cfg.identity_seed_hex)
        {
            return Ok(id);
        }
        let id = NodeIdentity::generate()?;
        cfg.identity_seed_hex = id.seed_hex();
        self.save(cfg)?;
        Ok(id)
    }

    /// Persists config atomically to disk, creating parent directories if needed.
    pub fn save(&self, cfg: &VexelConfig) -> Result<(), CoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| CoreError::Config(format!("failed to create config dir: {err}")))?;
        }
        let encoded = toml::to_string_pretty(cfg)
            .map_err(|err| CoreError::Config(format!("failed to serialize config: {err}")))?;

        let file_name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.toml");
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let tmp_path = self
            .path
            .with_file_name(format!(".{file_name}.{pid}.{seq}.tmp"));

        write_private_file(&tmp_path, encoded.as_bytes())?;
        fs::rename(&tmp_path, &self.path)
            .map_err(|err| CoreError::Config(format!("failed to replace config: {err}")))?;
        Ok(())
    }

    /// Parses any configured persistent access password `(salt, verifier)`.
    #[must_use]
    pub fn resolve_access_password(&self, cfg: &VexelConfig) -> Option<([u8; 16], [u8; 32])> {
        let salt_hex = cfg.access_password_salt_hex.trim();
        let hash_hex = cfg.access_password_hash_hex.trim();
        if salt_hex.is_empty() || hash_hex.is_empty() {
            return None;
        }
        let salt = decode_hex::<16>(salt_hex).ok()?;
        let hash = decode_hex::<32>(hash_hex).ok()?;
        Some((salt, hash))
    }

    /// Updates or clears the persisted access password on `cfg` using a fresh 16-byte salt.
    pub fn set_access_password(
        &self,
        cfg: &mut VexelConfig,
        password: &str,
    ) -> Result<(), CoreError> {
        let trimmed = password.trim();
        if trimmed.is_empty() {
            cfg.access_password_salt_hex.clear();
            cfg.access_password_hash_hex.clear();
        } else {
            let salt = random_bytes::<16>()?;
            let verifier = hash_password(trimmed, &salt);
            cfg.access_password_salt_hex = encode_hex(&salt);
            cfg.access_password_hash_hex = encode_hex(&verifier);
        }
        self.save(cfg)
    }
}

fn write_private_file(path: &PathBuf, bytes: &[u8]) -> Result<(), CoreError> {
    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .map_err(|err| CoreError::Config(format!("failed to open temp config: {err}")))?;
    file.write_all(bytes)
        .map_err(|err| CoreError::Config(format!("failed to write temp config: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vexel_core::{ThemePreference, WindowGeometry};

    #[test]
    fn test_ensure_identity_persists_across_reloads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = ConfigStore::new(dir.path().join("vexel.toml"));
        let mut cfg = store.load().expect("load default");
        let id1 = store.ensure_identity(&mut cfg).expect("ensure 1");
        let mut cfg2 = store.load().expect("reload");
        let id2 = store.ensure_identity(&mut cfg2).expect("ensure 2");
        assert_eq!(id1.peer_id(), id2.peer_id());
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = ConfigStore::new(dir.path().join("nested/config.toml"));
        let cfg = VexelConfig {
            theme: ThemePreference::Dark,
            window: WindowGeometry {
                width: 1440.0,
                height: 900.0,
            },
            ..VexelConfig::default()
        };
        store.save(&cfg).expect("save");
        let loaded = store.load().expect("load");
        assert_eq!(loaded, cfg);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(dir.path().join("nested/config.toml"))
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn test_set_and_resolve_access_password() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = ConfigStore::new(dir.path().join("cfg.toml"));
        let mut cfg = VexelConfig::default();
        store
            .set_access_password(&mut cfg, "s3cr3t")
            .expect("set pw");
        let (salt, hash) = store.resolve_access_password(&cfg).expect("resolved");
        assert_eq!(hash_password("s3cr3t", &salt), hash);
        assert_ne!(hash_password("wrong", &salt), hash);
    }
}
