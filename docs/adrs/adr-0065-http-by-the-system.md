# ADR-0065: HTTP by the system

**Status:** Accepted
**Date:** 2026-12-22, amended 2026-12-27
**Version:** 1.6

---

## Context

Futures run on the UI's thread, and work goes to others (ADR-0061), but an app had nothing to ask a
server with. The crates that do bring a TLS stack, a list of who to trust, a pool of connections and
often a runtime of their own, for each architecture. A phone has all of this already, set up by who
owns it: its proxies, the certificates its user trusts, its rules on what may go in the clear.

Images were read from memory or from files. A feed has theirs at addresses, a few hundred of them go
by in a throw, and most have left before they come.

## Decision

**The system asks.** `aratu-net` says what a request and an answer are, and why there may be none.
Who sends one is a function: `NSURLSession` on Apple systems, in `aratu-metal`, and
`HttpURLConnection` on Android, in `aratu-android`, on up to 16 threads of Java's that leave once
idle. Each has a cache on disk of 64 MB for what servers let be kept. A request goes with the handle
it gives: dropping that gives it up.

**A response is passed on in parts** (version 1.1). A platform tells its head, its bytes as they
arrive and its end to a `Receive`, once each in that order. `fetch` collects the parts, `save_to`
writes them to a file that appears once it is complete, and `stream` gives them to the app, as bytes
or line by line. There is one way to send a request on each platform, not one for each use.

**A body that nobody reads pauses its request** (version 1.3). A `Receive` says how many more bytes
it takes, which is asked after each part, and with no room left nothing more is read until
`RequestHandle::resume`. Only a stream ever runs out of it, with 1 MB unread: `LARGEST_UNREAD`, in
`aratu-ui`. On Android 14 and later no read is larger than the room (version 1.5), so exactly that
arrives. Before, the last part of 16 KB may go over it, and on Apple systems all that `NSURLSession`
has read. On Android the request leaves its thread meanwhile, so those that pause hold back no
others. On Apple systems its task is suspended.

**An app sees the headers that the server sent** (version 1.3). `HttpURLConnection` takes
`Content-Encoding` and `Content-Length` out of a body that it unpacks, so on Android we ask for gzip
and unpack it. A range is asked for with `Accept-Encoding: identity`, as browsers do, unless the app
says otherwise: its bytes would be those of the compressed body.

**What is sent stays where it is** (version 1.6, ADR-0136). A request has bytes that the app gave and
paths of files, and each platform reads them as the network takes them: `NSURLSession` from a file
that is mapped, Android in parts of up to 64 KB, which Java asks native code for.

**One contract, checked against a server on the device.** `aratu_net::conformance` has 32 cases, as
the backends have theirs (ADR-0008). They run on macOS and in the iOS simulator as tests, and on
Android in an app, `crates/aratu-android/examples/in_app`, as nothing else there has the system's
connections. They hold both to the same: redirects are followed, also from one scheme to another, a
POST that is sent elsewhere becomes a GET where browsers have it be, bodies come unpacked, cookies
are neither kept nor sent, `Authorization` and `Cookie` only go to the server that they were for,
and a time limit is on silence, not on the whole. A response has the address that it came from.

**`fetch` is a future**, of an address or a `Request`. Nothing goes before it is awaited. It ends
with the scope it was spawned in, and so does the request.

**`ImageSource::url`** is an image that is asked for once it is near sight, on the way that files
go: elements with one address share it, and what leaves before it came is given up. The answer goes
to the decoder from the thread it comes on, and the UI hears of it as pixels. One that failed is
asked for again the next time somebody shows it.

**Tests ask nobody.** `net::respond_with` answers for the servers, and in a headless app without it
nobody is there. A test that is about the servers calls `net::reach_servers` (version 1.2). The app
then asks as it does on the device, and `Headless::settle` waits for the answers.

## Alternatives Considered

- **`ureq` or `hyper` with `rustls`**, the same code everywhere. Every app would carry it, and it
  trusts and goes through what the phone does not. It is the way to go for Linux and Windows, which
  have nothing yet.
- **`HttpEngine`** on Android, which speaks HTTP/2 and 3, and is there from Android 14 on. Android
  11 to 13 would need the other as well. It fits behind the same function, and since ADR-0114
  Android 14 and later send with it.
- **An image element with an address of its own**, or a loader an app plugs in. An address is one
  more place that bytes come from.
- **Keeping the bytes of images in memory** next to their pixels. The cache on disk has them.
- **Reading a body to its end with no pause and one wake** (version 1.3), for an app that wants it
  whole. On the Android 17 emulator 32 MB took 96 to 136 ms in chunks that the app joins, and 127 to
  250 that way: the medians of three rounds of each.
- **Cookies as the system keeps them.** Apple's would be kept and Android's not, and an app that
  sends its own header would find another there.

## Consequences

On the Android 17 emulator, a list of 2,000 images from a server on the Mac, thrown down 16 times,
asked for 394 of them. Thrown back up to its start it asked for none.

`libmail.so`, which asks for nothing, is 2,797,936 bytes, from 2,707,352 before parts of texts,
fonts by design, sizes, keys and this.

Of a body of 32 MB that nobody reads, sent at 64 MB a second, the server could write 791 KB on
macOS, the same in 20 runs, and 2,047 KB on the Android 17 emulator. Without the pause it wrote all
of it on both.

`NSURLSession` hands over what it reads until the socket is empty, and only then heeds that its task
is suspended. A server that sends faster than it reads is not stopped: with one on the same Mac that
sent as fast as it could, 3 of 6 requests read all of their 512 MB. It also takes a gzip body that
ends early as complete if the response has as many bytes as it says. On Android that is an error.

`NSURLSession` takes a chunked body that ends without its last chunk as complete. One with a
`Content-Length` that is cut short is an error on both.

Both phones refuse `http` unless the app's manifest says otherwise, which is `Error::Untrusted`. An
Android app needs the `INTERNET` permission.

## References

- [ADR-0008](adr-0008-one-backend-contract-with-conformance-tests.md),
  [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0061](adr-0061-futures-on-the-uis-thread.md)
- [ADR-0068](adr-0068-websockets-with-a-protocol-of-our-own-on-android.md),
  [ADR-0114](adr-0114-the-http-engine-of-android-14.md)
- `crates/aratu-net/src/receive.rs`, `crates/aratu-net/src/conformance/requests.rs`,
  `crates/aratu-metal/src/net.rs`, `crates/aratu-android/src/net.rs`,
  `crates/aratu-android/java/dev/aratu/HttpClient.java`, `crates/aratu-ui/src/net.rs`
