# ADR-0146: What an App Needs of a Web Page

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.2, cookies of an app that is left

---

## Context

`aratu-web` showed a page, and an app knew its address, its title and why it did not load. That is enough for a
browser. A shop shows the page of a bank and has to know when it is done. A club has its members sign in on its own
page, and wants the token and not the page after it. A lawyer wants the button "I agree" after the last line.

Both systems have most of this, and each has a hole where one does not look for it. An iPhone has the new address
before it asks whether it may go there. Android asks about links and not about forms. What looks like a private page
on Android had the data of the one before it.

## Decision

### The rule, and who hears of it, are one call

`stop_at(["my-app://signed-in"], handler)` is for a page that leads through sites that nobody can list, such as
those of banks: there an app says where it ends. `stay_within(["https://pay.example"], handler)` is for a page that
has one site. In both the address is not loaded, and the handler gets it. Nobody can have the rule and forget the
rest, and links that lead out can be opened elsewhere by `stay_within([…], system::open_url)`.

A rule is for the whole page. A frame in it may be from anywhere, as the form of a bank in a shop is.

### An app names places, and does not compare texts

A place is a site, `https://pay.example`, all below one, `https://*.pay.example`, a part of one,
`https://shop.example/done`, or a scheme, `my-app:`. Scheme, host and port have to be the same, and a path counts up
to a `/`. An address is read as a browser reads it: what is before an `@` is no host, `..` is resolved, and so is
what a server may take for it, `%2e%2e%2f`. What is not understood is in no place. So
`https://pay.example.evil.example` and `https://pay.example/a/../b` do not get through.

What the app loads itself is free, also when the page comes back to it, but not where a server sends it from there.

The rule is looked up in Rust, on the thread that asks. That of the web view on Android is another one than that of
the app, and cannot wait for it.

### Each system is asked where it knows

An iPhone asks about each link, script, form, window and redirect. `WKWebView.URL` is the new address already by
then, so `url()` leaves out one that a rule catches while the page loads: it would show the token for a moment.

Android asks by `shouldOverrideUrlLoading`, but never about a form. For that there is `shouldInterceptRequest`, on
another thread. An answer with the status 204 leaves the page where it is, and nothing is sent. A form that its own
server sends on to another one, with the status 307 or 308, comes by neither. The page is left again as it begins.

A script may change the address with `history.pushState` and load nothing. The handler hears of that too, once.

### A private page is emptied before it begins

On an iPhone it has a `WKWebsiteDataStore` in memory, which lives as long as the `Page` and not as its web view.

The `WebView` of Android says of itself that private browsing is no longer supported. It has stores, which Google
calls profiles, for apps with its library `androidx.webkit`. That library asks the web view by interfaces that each
version keeps for all apps that were built before it, and `WebViewExtras.java` asks by the same ones, in 100 lines.
WebView 133 has all that is needed, and 130 did not. An older one does not load a private page, and says so by
`load_error`: it is never an open page instead.

A store is on the disk, and one that a process has used cannot be deleted by it. So there are as many as private
pages are open at once, `aratu-private-0` and on, and each is emptied: when the page has ended, and **also before it
begins**. An app that the system ended seven seconds after its page began had written what the page kept, and not
yet the list of its stores. In the next process a new store had the old folder, and `localStorage` still had what
the last page wrote.

### What is told of a page

`has_loaded()` is for a page that is there with its pictures. An address that only leads to another place of it,
`…/help#low`, loads nothing, and nobody would say that it has loaded. So the page stays loaded, and a script goes
there, which asks no server for a page that was made from a text either.

`http_error()` is the number with which the server refused a page. There is none for a page that is fine, as Android
tells no such number. An iPhone has the last pages in memory, and asks nobody again for one that somebody goes back
to, so the numbers of those that were refused are remembered.

`has_reached_end()` is for the button after the terms. It says that the last line **was** in sight since the page
loaded, and not that it is. The button takes some of the room of the page, which would then not be at its end any
more: the button would go, the page would grow, and the button would come again. A page that was read stays so when
it gets shorter with its room, as one with `min-height: 100vh` does, and when two fingers zoom it, which leaves its
proportions. One that is laid out anew, as when the phone is turned, has to be read again. It is told with
`content_size()` from what `scroll_offset()` followed, and nobody pays who does not ask.

Two moments would count a page as read that nobody has seen. Between a page and the next one neither phone tells
anything: as an iPhone sets the size of a shorter one, its scroll view moves to the end of it before it goes to the
top. And a page that a script writes at its end has finished before it is laid out, by 2 to 3 ms on a simulated
iPhone and by 59 to 114 ms on the emulator (Mac M4), and is as short as its first words until then. So for who asks
how far it is scrolled, a page has loaded once it is laid out: after two frames of it on an iPhone, which was right
for 33 of 33 pages up to a height of 680,000 points, and by `postVisualStateCallback` on Android.

### A page is asked by a `Request`

By `get` with any headers, or by `post` with a `form`, as the pages of banks for a card want it. Android can do no
more, so another request is a mistake on each system, which is told where it is made. A form is not sent again when
the page gets a new view. A page from a text can have an address, for its links, its pictures and what it may say.
An iPhone that is told to load it again would ask the server of that address, so it gets the text once more.

The headers are for the site that is asked. An iPhone takes all but `Authorization` along when a server redirects to
another one, which would hand it a key in `X-Api-Key`. So such a redirect is stopped, and the new address is asked
without them. Android leaves them out by itself, unless the other site is of the same domain. A web view that nobody
renewed since Android 11 came out, version 83, takes them along.

### Only a site that is named speaks to the app

`on_message("app", ["https://tides.example"], handler)` hears `app.postMessage("…")`, which is there before the
first script of the page. The system says of which site and which frame a text comes, and only the whole page is
heard.

### A test loads the page, and taps in it

In `Headless` a page asks the servers of the test (`respond_with`), follows their redirects, and has the title of
what they answer. `web::follow_link` goes to an address as a finger on a link does, by the same rules as on a phone.
`web::post_message`, `web::scroll_to_end` and `web::answer_scripts_with` do what the scripts and the reader of the
page would. Nothing of the page is drawn, and nothing of this is in an app that ships.

A session (ADR-0133) has what a page told and plays it again without a web view. Of each address it has the names of
the values and no value, for one of them may let somebody in.

### WebKit comes with the first page, since version 1.1

An iPhone loads what an app is linked to before the first line of the app, and WebKit brings 89 libraries of
the system along. So the app is not linked to it, and the first page that is shown loads it.

### Who signs in stays signed in, since version 1.2

The web view of Android writes a cookie up to 30 seconds after it came, as the source of Chromium says. An app that
its user left before that, and that the system ended or the user swiped away, had forgotten who signed in. So all
cookies are written as soon as a page goes out of sight, with the app or by itself. That is on a thread of its own, as
the call waits for the disk: 3 to 6 ms on the emulator (Mac M4).

## Alternatives Considered

- **A signal, `left_for() -> Option<String>`.** A signal that gets the value that it has tells nobody, so the second
  tap on the same link would do nothing.
- **A closure that an app decides by.** It gets a text, and the shortest way to compare it is wrong. The example in
  the reference of `react-native-webview` is `url.startsWith('https://reactnative.dev')`, which lets
  `https://reactnative.dev.evil.example` through.
- **`addJavascriptInterface`** for the words of a page on Android. Each frame gets it, of whatever site, and it is
  not told which one speaks.
- **The library `androidx.webkit`.** It would be the first one of Google in an app, for some ten calls.
- **A process of its own for private pages**, with a folder by `setDataDirectorySuffix`. Its view cannot be among
  those of the app.
- **To delete all cookies of the app** before and after. It signs the user out of the other pages.
- **To delete the stores of the last process by their names.** The web view writes their list some seconds late, so
  those of an app that crashed are not on it, and their folders are used again.
- **To draw the page of a test.** That takes a browser. An app is tested here, and not the site.

## Consequences

### Positive

- With `examples/browser` on a simulated iPhone (iOS 27.0) and an emulated phone (Android 17, WebView 157),
  2026-12-28: redirects, windows, forms and forms that are sent on do not lead out of a site, a private page finds
  nothing of the usual one and nothing of the last. On Android that is so after the app was ended in the middle too.
  These are tests of the project.
- With WebKit loaded late, an app that may show a page has its first frame after 442 ms, where it was 632 ms. One
  without `web` takes 420 ms. These are the medians of 16 starts of each, in turns, on the simulator of iOS 27.0 on
  an M4.

### Negative

- The first page waits for WebKit instead, for some 0.14 s on the simulator. The first web view holds the main
  thread there for 1.2 s anyway, as the system makes it.
- **On Android a form that a server sends on by 307 or 308 gets to the other server.** The app hears of it, and the
  page goes back at once.
- On Android what a private page keeps is on the disk while it is open. If the system ends the app, it stays there
  until the next private page.
- On the emulator (Mac M4) the store of a private page takes 46 ms of the main thread for the first one, and 13 to
  16 ms for each one after it. The page waits another 45 ms until its store is empty.
- On Android the headers of a request still go to another site of the same domain, from `a.example` to
  `b.a.example`.
- An app that shows a page and asks for nothing of this weighs 21 KB more on Android (0.5 %) and 31 KB more on an
  iPhone (0.8 %), and one that uses all of it 32 KB and 39 KB. One that shows no page weighs the same. These are the
  libraries for arm64 of `cargo aratu build --profile ship`.
- On a slow Android device a tap in a page can be taken for a long press if a field of the app had the keyboard
  before: the window of the page waits for the focus, and the finger with it (ADR-0066). On the emulator of a busy
  computer 3 of 22 taps were lost, and for two of them a long press was heard.
- A session that is played again shows `private` where an app shows the values of an address.
- The interfaces of the web view have no documentation. If one goes, a private page does not load, and says so.
- Linux and Windows still have no web view. A page says so by `load_error()` now, where it was empty before.
- On a Mac a PDF scrolls within its page, and nobody tells how far. It is never read to its end there.
- It was not tried on a phone in the hand. On a Mac it is the code of the iPhone, and only what tells the size of a
  page is another one: that was tried in a web view without a window.

## Prior Art

- [`WebViewCompat`](https://developer.android.com/reference/androidx/webkit/WebViewCompat) of Android: how a site is
  written, with `*.` for what is below one, and that a page speaks by an object with `postMessage`. Here a path may
  follow, and a scheme.
- [`ProfileStore`](https://developer.android.com/reference/androidx/webkit/ProfileStore) of Android: stores with
  names, of which one that was loaded cannot be deleted.
- [`nonPersistent()`](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/nonpersistent()) of Apple:
  a store in memory, for private browsing.
- [URL Standard](https://url.spec.whatwg.org/): what a browser takes for a `..` in a path, `%2e%2e` among it.
- [Reference of
  `react-native-webview`](https://github.com/react-native-webview/react-native-webview/blob/master/docs/Reference.md):
  `onShouldStartLoadWithRequest`, which is an alternative above, and `originWhitelist`, by which other addresses go
  to the system.
- [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252#section-8.12): an app must not ask for the password of somebody
  else's site in a view of its own. That is still for `sign_in` of `aratu-auth` (ADR-0069).
- [The store of cookies][cookies] in Chromium: when it writes. [`CookieManager.flush`][flush] of Android writes at once.

[cookies]: https://chromium.googlesource.com/chromium/src/+/refs/heads/main/net/extras/sqlite/sqlite_persistent_cookie_store.cc
[flush]: https://developer.android.com/reference/android/webkit/CookieManager#flush()

## References

- ADR-0066: Native views between the layers
- ADR-0069: Services of the system in crates of their own
- ADR-0121: A test does what a person can
- ADR-0133: A session that is played again
- [`aw_content_browser_client.cc`](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/android_webview/browser/aw_content_browser_client.cc)
  and
  [`aw_browser_context_store.cc`](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/android_webview/browser/aw_browser_context_store.cc)
  of Chromium: what `shouldOverrideUrlLoading` is not called for, and which folder a store gets
- `crates/aratu-web`, `crates/aratu-web/tests/apart.m`, `crates/aratu-android/tests/apps/PageApartTest.java`
