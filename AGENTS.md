# Agent & Contributor Guide

## Architecture Rules

1. **Unidirectional Crate Dependencies:** `app` -> `ui` & `infra` -> `net` -> `media` -> `core` -> `proto`. Never import `gpui` into `proto`, `core`, `media`, `net`, `relay`, or `infra`.
2. **Zero Unsafe & Zero Panics:** `unsafe_code = "deny"` and `unwrap_used = "deny"` are enforced workspace-wide. Propagate errors with `CoreError` or `anyhow::Result`.
3. **Fail-Closed Crypto:** Never fall back to plaintext or unverified identities. Every QUIC connection must bind its TLS 1.3 certificate digest to an Ed25519 signature.
4. **Keep Files Focused:** Keep modules concise (<= 250 lines).
5. **GPU Image Hygiene:** Always pass stale `Arc<RenderImage>` instances to `window.drop_image(...)` to avoid leaking `sprite_atlas` VRAM.

## Verification

Before committing any change, run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
