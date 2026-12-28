# ADR-0114: The HTTP Engine of Android 14

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.2

---

## Context

On Android `HttpURLConnection` sent every request (ADR-0065). It has a thread for each, speaks only
HTTP/1.1, and hands a body over in pieces of 8 KB. Of 30 small files from one server it opens a
connection for each of the first 16.

Android 14 brought `android.net.http.HttpEngine`, which is the network of Chrome as a part of the
system: HTTP/2 and 3, Brotli, and reads into a buffer of ours. ADR-0065 left it out because Android
11 to 13 need the other one as well. An app that has the same engine inside its package, where it
takes 6.5 MB, read a body of 32 MB in 32 ms, where one of Aratu took 113.

## Decision

**Android 14 and later send with the engine**, in `EngineTask`, and older ones as before, in
`ConnectionTask`. Both are an `HttpTask`, `HttpClient` picks one, and nothing changes in Rust or for
an app.

**The engine starts with the first request**, on a thread of its own. An app that never sends one
pays nothing. One that has sent some in an earlier run starts it right after its first frame is
shown (version 1.1): it is likely to send others. The folder of the cache tells.

**One contract for both.** The cases of `aratu_net::conformance` run twice on the emulator, with
each client, so that the older one is still tested on a phone that no longer needs it.

**The buffer grows with the body**, from 16 KB to 256, each time a read fills it. Small answers get
a small one, and large bodies take large reads.

**A stream that pauses asks for no more** (ADR-0065). There is no thread that waits, and what nobody
reads stays in the network.

**A second request for a URL goes without the cache** while the first is on its way. The cache of
the engine lets one request wait until another for the same URL has its headers, so 40 at once to a
server that takes 50 ms would take two seconds.

**A server without a certificate** can be reached in development, whatever its address is, as it is most often the
computer beside the phone. An app that is shipped reaches those on the phone itself and those named `.local`, as
`NSAllowsLocalNetworking` lets one on an iPhone (version 1.2). Until then the same app in development reached its
server on an iPhone, and not on Android.

**The permission `ACCESS_NETWORK_STATE`** is in the manifest of every app that has `INTERNET`.
Nobody is asked for it. The engine ends an app that does not have it, so without it the older client
is used.

## Alternatives Considered

- **The engine in the package of the app**, as a library. Android 11 to 13 would have it too,
  for 6.5 MB in each app.
- **To start the engine with the app**, so that the first request does not wait for it. Every app
  would pay its memory, also one that never asks for anything. In one that has asked before, it
  takes processors from the first frame: `examples/mail` started in 95, 99 and 110 ms without, and
  in 107, 109 and 154 with it, the medians of 8 starts in three rounds.
- **To send a request of our own ahead**, to a port that the engine refuses by itself. The next one
  is as fast without it, once the engine is there.
- **The older client for the first request**, and the engine once it is there. Each has a cache of
  its own, and an app would see two behaviors.
- **A buffer of one size.** With 64 KB a body of 32 MB takes 24 ms, and with 256 it takes 15; but
  then an answer of 1 KB takes 1.2 ms and not 0.5, for the buffer has to be cleared.

## Consequences

Android 17 emulator, 2026-12-26, release builds, with a server on the emulator itself unless it says
otherwise. Medians, except for the first request:

| | `HttpURLConnection` | `HttpEngine` |
| --- | --- | --- |
| Head of the first request, 4 starts | 6 to 19 ms | 21 to 38 ms |
| A request of 1 KB after it | 0.5 to 0.9 ms | 0.5 ms |
| A body of 32 MB | 62 to 67 ms | 15 ms |
| 30 files of a CDN over HTTPS, all, cold | 281, 1,068 and 1,679 ms | 259, 262 and 276 ms |
| The same again, warm | 205, 230 and 325 ms | 70, 104 and 126 ms |
| Memory before any request | 11.8 MB | 11.8 MB |
| Memory after one and after ten | 13.9 and 15.1 MB | 17.6 and 17.6 MB |
| Memory after the files of the CDN | 19.5 to 21.7 MB | 20.6 to 20.9 MB |

- **The first request of a run waits for the engine**, which works for about 28 ms before its first
  answer. Without the cache or without QUIC it is the same. In an app with a screen, one sent 0.4 s
  after it opened was answered in 10.7 ms, in 32.7 before version 1.1, and in 10.2 by the older
  client: medians of 9 and 10 starts in turns, on a busy Mac. One sent while the app opens still
  waits, for 54 ms and not 15. From a public server that is 734 and 723 ms.
- An app that has sent requests once has the memory of the engine in each run, also when it sends
  none.
- **An app with few and small requests has 2.5 MB more.** One that asks a server over HTTPS for
  several things has no more than before, for then the older client has a thread and a connection
  for each.
- An app that never uses the network starts as before: 1,377 ms before and 1,270 after, medians of
  13 starts, and 11.7 MB with both. Its code is 9 KB larger.
- **A server that only speaks HTTP/1.1 gets 6 connections**, as from a browser, and not 16: 40
  requests to one that takes 50 ms to answer take 370 ms and not 170.
- Both clients follow the network security configuration of the app: which servers need no certificate, and
  whose certificates are trusted. They use the proxy of the system and keep no cookies. The first
  three were checked by hand, with three manifests and `settings put global http_proxy`.
- `NetworkException` has no code for a certificate. `EngineTask` finds it in the message, by
  `ERR_CERT_` and `ERR_SSL_`.

## Prior Art

- [Cronet](https://developer.android.com/develop/connectivity/cronet), the network of Chromium as a
  library, and [`HttpEngine`](https://developer.android.com/reference/android/net/http/HttpEngine),
  which Android has in the system.

## References

- [ADR-0065](adr-0065-http-by-the-system.md)
- `crates/aratu-android/java/dev/aratu/EngineTask.java`, `ConnectionTask.java`, `HttpClient.java`,
  `crates/aratu-android/examples/in_app/main.rs`, `crates/aratu-net/src/conformance/requests.rs`
