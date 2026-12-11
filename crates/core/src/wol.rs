use std::net::UdpSocket;

use crate::CoreError;

/// Parses a MAC address (`AA:BB:CC:DD:EE:FF`, `AA-BB-CC-DD-EE-FF`, or `AABBCCDDEEFF`).
pub fn parse_mac(raw: &str) -> Result<[u8; 6], CoreError> {
    let hex: String = raw.chars().filter(char::is_ascii_hexdigit).collect();
    if hex.len() != 12 {
        return Err(CoreError::Validation(
            "MAC address must contain 12 hex digits".to_owned(),
        ));
    }
    let mut mac = [0u8; 6];
    for (idx, byte) in mac.iter_mut().enumerate() {
        let off = idx * 2;
        *byte = u8::from_str_radix(&hex[off..off + 2], 16)
            .map_err(|err| CoreError::Validation(format!("invalid MAC hex: {err}")))?;
    }
    Ok(mac)
}

/// Formats a parsed MAC address into canonical `AA:BB:CC:DD:EE:FF` notation.
#[must_use]
pub fn format_mac(mac: [u8; 6]) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]
    )
}

/// Builds a 102-byte IEEE 802.3 Wake-on-LAN magic packet (`6x 0xFF` + `16x MAC`).
#[must_use]
pub fn magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut pkt = [0xFFu8; 102];
    for chunk in pkt[6..].as_chunks_mut::<6>().0 {
        chunk.copy_from_slice(&mac);
    }
    pkt
}

/// Broadcasts a Wake-on-LAN UDP magic packet to port 9 (and optional target IP `:9`).
pub fn send_wake_on_lan(mac_raw: &str, target_ip: Option<&str>) -> Result<(), CoreError> {
    let mac = parse_mac(mac_raw)?;
    let pkt = magic_packet(mac);
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|err| CoreError::Network(err.to_string()))?;
    sock.set_broadcast(true)
        .map_err(|err| CoreError::Network(err.to_string()))?;
    sock.send_to(&pkt, "255.255.255.255:9")
        .map_err(|err| CoreError::Network(format!("WoL broadcast failed: {err}")))?;
    if let Some(ip_str) = target_ip
        && let Ok(ip) = ip_str.parse::<std::net::IpAddr>()
    {
        let _ = sock.send_to(&pkt, std::net::SocketAddr::new(ip, 9));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_magic_packet_format_and_parse_mac() {
        let mac = parse_mac("aa-bb-cc-dd-ee-ff").expect("valid mac");
        assert_eq!(format_mac(mac), "AA:BB:CC:DD:EE:FF");
        let pkt = magic_packet(mac);
        assert_eq!(&pkt[..6], &[0xFF; 6]);
        for chunk in pkt[6..].as_chunks::<6>().0 {
            assert_eq!(chunk, &mac);
        }
        assert!(parse_mac("12:34").is_err());
    }
}
