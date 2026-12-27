# ADR-0068: WebSockets, with a protocol of our own on Android

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

HTTP goes through the system (ADR-0065): its TLS, its certificates and its rules. Apple's systems
have WebSockets in the same place, `NSURLSessionWebSocketTask`. Android has none that an app may
use: the OkHttp inside it is private, and `HttpEngine` has no interface for them.

## Decision

**The system on Apple's side, and RFC 6455 in Rust on Android's.** `aratu_net::websocket::Client`
has the protocol and no connection: it takes the bytes that arrive and returns the ones to send.
That is some 500 lines with the handshake, frames, SHA-1 and Base64, and the tests are the examples
of the specification, frames against its rules and damaged ones.

**Java opens the connection.** `SocketClient` has a thread that reads and one that writes, on an
`SSLSocket` that verifies the host, with the certificates that the app's network security
configuration allows. It refuses `ws` where that forbids clear text.

**One contract.** The ten cases of `socket_cases!` run on macOS, in the iOS simulator and in an app
on Android, next to those of HTTP: messages of 0 to 3 MB in order, pings, both ways to close, a lost
connection, a refusal, and silence for longer than the timeout.

**`WebSocket` in `aratu-ui` is a handle.** `connect` returns once the handshake is done, `receive`
waits for a message, and the socket closes with its last clone, so that one spawned by an element
closes when the element goes. `net::accept_sockets_with` gives a test the server's end.

## Alternatives Considered

- **`tungstenite`.** The usual crate, and well tested. It brings six more, for both ends of a
  protocol of which the client is the small half, and it wants a blocking stream to drive.
- **The protocol in Java.** The same work where no test of `cargo` reaches it, and not there for
  Linux and Windows.
- **OkHttp as a library.** It would be the first dependency of the Java side, 800 KB with Okio and
  the Kotlin library.

## Consequences

Against two public servers over TLS, and against certificates for another host, expired and
self-signed, both sides behave the same: they talk to the first and refuse the others as
`Error::Untrusted`.

There is no compression of messages, no choice of a subprotocol, and no proxy on Android. Nothing
reconnects by itself, and nothing tells that a server is gone while no message is sent.

`NSURLSession` sometimes ends the connection without a close frame when a socket is dropped in the
same instant that it opened. After one message it always sent it, in 24 runs of 27 tests with 12 at
a time.

A socket does not live in the background: both systems suspend the app.

## Prior Art

- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455), the WebSocket protocol. Its examples are tests
  here.

## References

- [ADR-0065](adr-0065-http-by-the-system.md), [ADR-0061](adr-0061-futures-on-the-uis-thread.md)
- `crates/aratu-net/src/websocket/`, `crates/aratu-net/src/conformance/sockets.rs`,
  `crates/aratu-metal/src/net/websocket.rs`, `crates/aratu-android/src/net/websocket.rs`,
  `crates/aratu-android/java/dev/aratu/SocketClient.java`, `crates/aratu-ui/src/net/websocket.rs`
