/// Sets the active application locale.
pub fn init_i18n(locale: &str) {
    let normalized = if locale.trim().is_empty() {
        "en"
    } else {
        locale.trim()
    };
    rust_i18n::set_locale(normalized);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_ui_keys_resolve_in_en() {
        init_i18n("en");
        assert_eq!(rust_i18n::t!("app.title").as_ref(), "AirDesk");
        for (key, expected) in [
            ("app.title", "AirDesk"),
            ("app.version", "v1.2"),
            ("sidebar.all_devices", "All Devices"),
            ("sidebar.favorites", "Favorites"),
            ("sidebar.recent", "Recent Connections"),
            ("sidebar.shared_files", "Shared Files"),
            ("sidebar.team_lan", "Team Workspace"),
            ("sidebar.security", "Permissions & Security"),
            ("sidebar.preferences", "Preferences"),
            ("sidebar.ready_badge", "Ready • AirLink 2.0"),
            (
                "sidebar.drop_hint",
                "Drop files here to AirDrop to active session",
            ),
            ("sidebar.encrypted", "End-to-End Encrypted"),
            ("header.devices", "Devices"),
            ("header.recent", "Recent"),
            ("header.file_transfer", "File Transfer"),
            ("header.team", "Team"),
            (
                "connect.remote_target_placeholder",
                "Connect to Mac, PC, or ID (e.g. VX-XXXX-XXXX)...",
            ),
            ("connect.connect_btn", "Connect →"),
            ("connect.card_connect_btn", "Connect"),
            ("connect.loopback_btn", "View Screen"),
            ("connect.allow_remote", "Allow remote:"),
            ("connect.perm_audio", "Audio"),
            ("connect.wake_btn", "Wake on LAN"),
            ("connect.add_computer", "Add Computer"),
            ("security.title", "Permissions & Security"),
            ("security.audio_label", "Allow Remote Audio Streaming"),
            (
                "session.connecting",
                "Establishing AirLink 2.0 QUIC tunnel...",
            ),
            ("session.upload", "Upload"),
            ("session.download", "Download"),
            ("session.pill_end", "End Session"),
            ("files.sync_folder", "Sync Folder"),
            ("files.active_transfers", "Active Transfers"),
            ("settings.save_btn", "Save Settings"),
            ("settings.saved_toast", "Preferences saved"),
        ] {
            assert_eq!(
                rust_i18n::t!(key).as_ref(),
                expected,
                "missing i18n key {key}"
            );
        }
    }
}
