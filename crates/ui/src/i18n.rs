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
        assert_eq!(rust_i18n::t!("app.title").as_ref(), "Vexel");
        for (key, expected) in [
            ("app.title", "Vexel"),
            ("app.subtitle", "Zero-trust QUIC + GPUI Remote Desktop"),
            ("sidebar.connect", "Connect"),
            ("sidebar.lan", "LAN Peers"),
            ("sidebar.address_book", "Address Book"),
            ("sidebar.settings", "Settings"),
            ("sidebar.active_sessions", "Active Sessions"),
            ("connect.host_card", "This Device (Host)"),
            ("connect.peer_id_label", "Peer ID"),
            (
                "connect.remote_target_placeholder",
                "Enter Peer ID, ip:port, or 'loopback'...",
            ),
            ("connect.password_placeholder", "Access password (optional)"),
            (
                "connect.alias_placeholder",
                "Alias for address book (optional)",
            ),
            ("connect.connect_btn", "Connect"),
            ("connect.loopback_btn", "Launch Loopback Demo"),
            ("connect.lan_title", "Discovered on LAN (mDNS)"),
            (
                "connect.lan_empty",
                "Scanning local network for Vexel peers...",
            ),
            (
                "address_book.search_placeholder",
                "Filter saved peers (fuzzy search)...",
            ),
            (
                "address_book.empty",
                "No saved peers yet. Connect to a peer to save it.",
            ),
            ("address_book.no_matches", "No matching peers."),
            ("session.connecting", "Establishing QUIC TLS 1.3 tunnel..."),
            ("session.keyframe", "Keyframe"),
            ("session.files", "Files"),
            ("session.files_title", "Remote Files"),
            ("theme.toggle", "Toggle Theme"),
            ("theme.system", "System"),
            ("theme.light", "Light"),
            ("theme.dark", "Dark"),
            ("command.open_palette", "Command Palette (Cmd+K)"),
            ("command.palette_title", "Quick Actions"),
            (
                "command.palette_hint",
                "Jump to a section, launch loopback, or toggle theme",
            ),
            ("settings.title", "Preferences"),
            ("settings.theme_label", "Appearance"),
            ("settings.relay_label", "Relay Server (host:port)"),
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
