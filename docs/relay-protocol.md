# Kinlink relay compatibility

Cargo.lock pins iroh and iroh-relay 1.7.0. A Worker can serve this client. Cloudflare [hibernating WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/) preserve binary messages and socket attachments. The client accepts a challenge even when it offered TLS exporter authentication. Never trust the exporter header at a TLS terminator.

## Connect and prove identity

See iroh-relay/src/http.rs, client.rs and protos/handshake.rs (message_to_sign, authenticate and write_frame). GET /relay uses WebSocket 13 with Connection and Upgrade, Sec-WebSocket-Key and Sec-WebSocket-Protocol. Return 101 selecting iroh-relay-v3 from the offered list. Reject offers without v3. Ignore x-iroh-relay-client-auth-v1 and optional bearer credentials. Versions 1 and 2 omit URL binding.

Each binary message starts with a QUIC varint (one byte for these tags). Send 0 and 16 fresh random bytes. Expect postcard frame 1, 32 raw endpoint bytes, length byte 64 and 64 signature bytes. Check allowlist membership and strict Ed25519 verification over 32 bytes derived by BLAKE3 derive_key with context `iroh-relay handshake v3 challenge signature` and input nonce followed by UTF-8 canonical base URL. For root deployments use the HTTP(S) origin plus slash, without default port or trailing DNS dot (iroh-base RelayUrl::signature_canonical). Consume the challenge once. Send 2 alone on success or 3 with a postcard reason and close.

## Route packets

See protos/common.rs and protos/relay.rs. Limit whole packets to 65536 bytes even though the transport allows 1 MiB. Tags 4 and 5 contain destination (32 bytes), ECN (1), batch segment size (2 big-endian bytes for 5 only, zero means packed), and opaque data. Forward as 6 and 7 with authenticated source replacing destination. Tag 8 reports a departed ID (32). Echo 9 as 10 with identical 8 bytes. Peers ping at 15-second intervals. Server-only optional notices include 11 (health text), 12 (two u32 millisecond intervals) and 13 (one status byte). Client keepalive permits the object to sleep between events. No UDP discovery, QAD or direct sockets are needed because src/wire.rs clears IP transports and address lookup. GET /ping can answer HTTP probes.
