# Vexel

Ultra-fast, zero-trust **Pure Rust + GPUI** remote desktop built over **QUIC (TLS 1.3)** with Ed25519 peer identities, dirty-tile LZ4 compression, automatic mDNS LAN discovery, and a standalone signaling/relay server.

## Architecture

- **`vexel-proto`** (`crates/proto`): Ed25519 deterministic `PeerId` (`VX-XXXX-XXXX`), `postcard` length-prefixed wire schemas, and BLAKE3 salted password hashing.
- **`vexel-core`** (`crates/core`): Pure domain models, settings, fuzzy search (`nucleo-matcher`), and errors (zero GPUI/I/O dependencies).
- **`vexel-media`** (`crates/media`): Multi-OS screen capture (`xcap` — ScreenCaptureKit/DXGI/PipeWire/X11), `64x64` BLAKE3 + `lz4_flex` tile-delta encoder/decoder, mouse/keyboard injection (`enigo`), deduplicated clipboard sync (`arboard`), and path-safe chunked file transfer.
- **`vexel-net`** (`crates/net`): `quinn` QUIC transport with QUIC Datagrams for low-latency video + independent reliable streams for input, clipboard, and file transfer; fail-closed TLS 1.3 cert-digest binding to Ed25519 signatures; `mdns-sd` LAN peer discovery; and relay signaling client.
- **`vexel-relay`** (`crates/relay`): Standalone zero-knowledge QUIC signaling and relay server.
- **`vexel-infra`** (`crates/infra`): Atomic TOML config, SQLite peer address book (`rusqlite`), rotating `tracing` logs, and Tokio runtime.
- **`vexel-ui`** (`crates/ui`): Pure GPUI 120Hz desktop interface (`RemoteCanvas` GPU rendering with `window.paint_image` + `window.drop_image`, multi-session tabs, LAN discovery panel, address book, command palette `Cmd/Ctrl+K`).
- **`vexel`** (`crates/app`): Desktop binary (`mimalloc`, OS tray, `--host` headless daemon, `--relay <addr>` server).

## Quickstart

```bash
# Run desktop app (starts QUIC host + mDNS discovery + GPUI workspace)
just dev

# Run headless host only
cargo run -p vexel -- --host

# Run standalone signaling & relay server
just relay 0.0.0.0:4243

# Verify lint, formatting, and all tests
just lint && just test
```

Inside the app, click **Launch Loopback Demo** (or type `loopback`) to test full end-to-end QUIC TLS 1.3 + Ed25519 + TileDelta GPU rendering locally on a single machine.

## License

Dual-licensed under MIT or Apache-2.0.
