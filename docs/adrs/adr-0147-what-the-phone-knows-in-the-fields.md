# ADR-0147: What the phone knows, in the fields that ask for it

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

A phone keeps the passwords of its user, reads the code in a message, and knows a name and an address. It
offers them over the keyboard, and offers to save a password that was typed, if it knows what a field is for.
A field of Aratu could not say so, and an app had none of it.

Both systems look for the fields in the tree of their views. Aratu has one native field, which goes to
whatever is written in (ADR-0026), so there was no second one that a user name could be in.

What nobody writes, nobody has. An app that has to say of each field what it is for, and to call something
once its form was sent, forgets one of the two, and nobody notices before the app is in a store.

## Decision

### A field that says nothing is for what it looks like

`Autofill` has what both systems know: `Username`, `Password`, `NewPassword`, `OneTimeCode`, and parts of a
name and an address. `.autofill(Autofill::OneTimeCode)` says it. Nothing has to be said of an account:

- A `secure` field takes a password. Two of them take a new one, and of three the first takes the old one.
- The field for the user name is the one before the first password: the nearest that asks for an e-mail, or
  else the nearest that takes a line of letters.
- A `secure` field with the keyboard for numbers is `Off`: it is more often the code of an app than the
  password of an account. A search is `Off` too.
- The keyboards for an e-mail and a telephone say that much about their field.

What a field is for also sets its keyboard, its capitals, and that nothing is corrected, where the app does
not. One for a password is `secure`.

### A form is what is on one page

The fields of one screen of a `stack` or of one dialog belong together, in the order in which they are read.
The phone hears of them once somebody writes in one that it may fill in, and then of each change: which there
are, where, and what is in them. An app without such a field, or in which nobody wrote yet, does nothing for it.

**A form whose password has left the screen is done**, and what is in it is offered to be saved. UIKit, Android
and Compose take it so, and it is what an app does in any case: it signs in and shows what is inside. So
nothing has to be called. It is not done

- while a dialog is over it, such as one that says that the password is wrong,
- while it is `disabled`, as it waits for its server,
- while another field for a password takes the place of the one that left, as when a form to sign in becomes
  one to sign up.

A name that was asked for on the page before goes along with the password. An app whose user gave up empties
the fields: neither system offers to save nothing.

### An iPhone gets a native field for each

UIKit puts the fields of a window in a group, fills in all of them, and offers to save what is in one for a
password as it leaves the window (found by trying on iOS 27.0, and the same in the libraries of iOS 18.3). It
counts a field that is not hidden, has a size, is on the screen, and is not clear. The field of Aratu is clear. So
each field of a form gets a `UITextField` of its own, at its place, in a view without a size that clips: UIKit
counts them, and nothing of them is seen. The one that is written in is the one that has the keyboard. All others
of the app go on sharing one.

UIKit fills in like somebody who types: it gives the focus to one field after the other and changes the text
in each, in one turn of the run loop. What it changed in a field that is not written in comes to the app as
`Input::Fill`, and if it ends in another field than it began in, `Input::FocusField`.

A native field leaves the window only as its form is done, after the next field has the keyboard, so that the
keyboard stays where it is. One that leaves while its form stays is turned off first, as UIKit does not offer
to save from such a one.

**The row that offers a password comes after the keys.** From a field for a name to one for a password, UIKit
first tells how high the keys alone are, and 0.03 to 0.4 seconds later the row over them. A button over the
keyboard went from 508 points to 535 and back, for one frame. So does a view of UIKit that is pinned to the
guide between two fields of UIKit. Here the screen goes at once to where the row will be, by the height that it
had the last time. If none comes within a second, as where the phone offers nothing, the screen goes on to the
keys, and remembers that. It does not if the keyboard came as high as it stays, as the row may have been there
from the start, and a row that comes later still is remembered too. A name beside a new password has no row, and
the panel for a new password is there at once.

### On Android they are children of the one view

`FillableFields` tells the autofill service of virtual children of the view that has the input method, with the
hints of AndroidX, and it is told to `commit` as the form is done. An address to sign in with is told as a
name and an address, and one beside a new password as a new name. The menu of a field has "Autofill".

### A site and its app share their passwords

`passwords = ["https://example.com"]` in `Cargo.toml` gives an iPhone the associated domain
`webcredentials:example.com`, without which it makes up no password, and Android the `asset_statements` of its
manifest. The site has to agree, by the files that `aratu links` writes, together with those for links
(ADR-0129), and that `aratu links --check` looks for.

### An app that asks for none of it does not have it

`secure`, `autofill` and `keyboard` put the functions for forms in their place, and nothing else names them. So
an app that calls none of the three is linked without them. In the same way only a field names the editor of the
system, which every app for an iPhone had until now.

### What is secret is in no session

A tape (ADR-0133) has as many letters as were filled in, and none of them, if the field is for a password.
`Headless::autofill` fills in what the test says, and `Headless::offered_password` tells what would be saved.

## Alternatives Considered

- **Something to call once a user has signed in.** It would be forgotten. iOS 26.2 has one, in
  `ASCredentialDataManager`, for Swift alone, and the one before it, `SecAddSharedWebCredential`, is deprecated.
  Both need the site. Beside what UIKit does by itself they ask a second time.
- **The one native field, with another type each time.** UIKit fills in the field that has the focus and no
  other, and has a password without a name, which it does not save.
- **Native fields from the start.** A screen with a password would pay for them before anybody writes.
- **A group that the app makes**, as in Flutter. It is one more thing to leave out, and a page is one already.
- **An error for a password without a name before it.** The name is often on the page before, or known.

## Consequences

Small apps as they ship (arm64, profile `ship`), in bytes, before and with this and ADR-0149:

| | Android before | Android now | iPhone before | iPhone now |
| --- | ---: | ---: | ---: | ---: |
| A text and a button | 4,036,560 | 4,037,680 | 3,787,808 | 3,771,248 |
| With two plain fields | 4,086,904 | 4,090,144 | 3,853,744 | 3,870,208 |
| With an e-mail and a password | 4,087,080 | 4,109,144 | 3,853,744 | 3,886,784 |

A letter typed in a plain field takes 96,714 instructions, and took 96,547. In a form to sign in it takes 120,646,
and took 115,281: the texts are compared with those that the phone knows, and the fields are looked up again only
as one comes or goes. A frame of a list takes as many as before, within 0.4 % (`Headless`, release, on an M4, the
least of nine runs each).

- **Nobody has seen it with an account.** On the simulator UIKit takes the fields together, fills in both by its
  own code, with a text from the test, and shows its sheet as the page leaves. On the emulator a service of the
  test is asked, fills in, and is given what to save. No password of a phone was read or written. The strong
  password of an iPhone needs an app that is signed for its site.
- **UIKit shows its sheet over the next screen**, as in all apps, and an app has no say in when.
- **A form that is only half filled in is not offered**: both systems want a name and a password. An iPhone does
  not offer either what an app wrote into its fields by itself, as by a button that fills in an example.
- **One page is one form.** Two on the same page, to sign in and to sign up, are taken for one. A page that
  shows one of them at a time is right.
- **A computer fills in nothing.** `Autofill` still chooses what a field looks like and what is not corrected.

## Prior Art

- [Password AutoFill](https://developer.apple.com/documentation/security/password-autofill) and
  [Enabling Password AutoFill on a text input view](https://developer.apple.com/documentation/security/enabling-password-autofill-on-a-text-input-view):
  the types of the fields, the associated domain, and that the system finds the name by itself in many cases.
- [Optimize your app for autofill](https://developer.android.com/identity/autofill/autofill-optimize): the
  hints, and `commit` for an app that shows its screens in one activity.
- [Autofill in Compose](https://developer.android.com/develop/ui/compose/text/autofill), and
  [`AndroidAutofillManager`](https://android.googlesource.com/platform/frameworks/support/+/refs/heads/androidx-main/compose/ui/ui/src/androidMain/kotlin/androidx/compose/ui/autofill/AndroidAutofillManager.android.kt):
  a toolkit with one view that tells of virtual fields, and commits once none of them is on the screen.
- [`HintConstants`](https://developer.android.com/reference/androidx/autofill/HintConstants): the names of the hints.
- [Seamless credential sharing](https://developers.google.com/identity/credential-sharing/set-up) and
  [Supporting associated domains](https://developer.apple.com/documentation/xcode/supporting-associated-domains): the
  files of a site. That the site has to name itself for Android too is from the first.
- [`ASCredentialDataManager`](https://developer.apple.com/documentation/authenticationservices/ascredentialdatamanager):
  the call that is an alternative above.
- [Saving Passwords for AutoFill in iOS 26.2](https://www.corbado.com/blog/ios-password-autofill-save-prompt): tried on
  a phone, that call asks a second time beside UIKit, and what code writes into the fields is not offered.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0129](adr-0129-files-an-owner-a-place-and-a-site.md),
  [ADR-0133](adr-0133-a-session-that-is-played-again.md),
  [ADR-0136](adr-0136-what-every-second-app-needs.md)
- `crates/aratu-ui/src/host/fields/{purpose,form,order,hooks}.rs`, `crates/aratu-ui/src/headless/filling.rs`,
  `crates/aratu-metal/src/uikit/editor/form.rs`, `crates/aratu-android/java/dev/aratu/FillableFields.java`,
  `crates/aratu-cli/src/web_links.rs`
- The tests: `crates/aratu-ui/src/tests/field/filled_in.rs`, `crates/aratu-metal/tests/passwords.m`, and
  `PasswordsTest.java` with its `PasswordKeeper.java` in `crates/aratu-android/tests/apps`
