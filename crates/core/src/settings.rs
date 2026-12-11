use serde::{Deserialize, Serialize};

const MIN_WINDOW_WIDTH: f32 = 900.0;
const MIN_WINDOW_HEIGHT: f32 = 600.0;
const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
const DEFAULT_WINDOW_HEIGHT: f32 = 820.0;

/// User-selected application theme mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    System,
    #[default]
    Light,
    Dark,
}

/// Persisted window dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub width: f32,
    pub height: f32,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
        }
    }
}

impl WindowGeometry {
    /// Clamps window dimensions to safe minimum bounds.
    #[must_use]
    pub fn clamped(self) -> Self {
        let width = if self.width.is_finite() {
            self.width.max(MIN_WINDOW_WIDTH)
        } else {
            DEFAULT_WINDOW_WIDTH
        };
        let height = if self.height.is_finite() {
            self.height.max(MIN_WINDOW_HEIGHT)
        } else {
            DEFAULT_WINDOW_HEIGHT
        };
        Self { width, height }
    }
}

/// Top-level Vexel configuration persisted atomically to TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct VexelConfig {
    pub theme: ThemePreference,
    pub locale: String,
    pub window: WindowGeometry,
    pub device_name: String,
    pub listen_port: u16,
    pub relay_addr: String,
    pub allow_incoming: bool,
    pub allow_keyboard_mouse: bool,
    pub allow_clipboard: bool,
    pub allow_audio: bool,
    pub target_fps: u8,
    pub identity_seed_hex: String,
    pub access_password_salt_hex: String,
    pub access_password_hash_hex: String,
}

impl Default for VexelConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::default(),
            locale: "en".to_owned(),
            window: WindowGeometry::default(),
            device_name: default_hostname(),
            listen_port: 4242,
            relay_addr: String::new(),
            allow_incoming: true,
            allow_keyboard_mouse: true,
            allow_clipboard: true,
            allow_audio: true,
            target_fps: 60,
            identity_seed_hex: String::new(),
            access_password_salt_hex: String::new(),
            access_password_hash_hex: String::new(),
        }
    }
}

fn default_hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "AirDesk-Node".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_bounds_clamped() {
        let g = WindowGeometry {
            width: 100.0,
            height: -1.0,
        }
        .clamped();
        assert!(g.width >= MIN_WINDOW_WIDTH);
        assert!(g.height >= MIN_WINDOW_HEIGHT);
    }

    #[test]
    fn test_config_defaults() {
        let cfg = VexelConfig::default();
        assert_eq!(cfg.listen_port, 4242);
        assert_eq!(cfg.target_fps, 60);
        assert!(cfg.allow_incoming);
    }
}
