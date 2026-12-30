# ADR-0158: Contacts and Appointments without a Permission

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

An app that calls a customer, shares a ride or plans a visit wants one person of the contacts, and one more line in the
calendar. The usual way is to ask for all of both: a question that many refuse, a reason that the stores want to read,
and data of people who were never asked. Both systems have a screen of their own for each, in which the user gives the
app what it needs and nothing else.

## Decision

`pick_contact().await` and `pick_contacts().await` open that screen, and return a name with its phone numbers and
addresses. `Appointment::new("Visit", begins, ends).place("Pier 3").add().await` opens the one of the calendar, where the
user may change it before they keep it. They are in `system`, beside `pick_photos` and `pick_files`, which work the same
way (ADR-0129), and there is no function that reads all contacts or writes into a calendar unseen.

### On an iPhone

`CNContactPickerViewController` and `EKEventEditViewController` are of another process, and the app gets what was chosen.
The one for events is so since iOS 17. Before that it needs the permission, so `add` returns `false` there. Both
frameworks are loaded at the first call, as each brings many others with it.

### On Android

Version 17 has a picker that gives all numbers and addresses of whom the user chose, once. An app that is not made for
that version has to say that it means the one of the system, or it is offered an empty list of apps. Before it there is
a picker that gives a single number, as the rest of a contact is only for an app that may read all of them. So an older
phone gives the name and the number that was tapped. The calendar is asked by an intent. It does not tell whether the user kept the
appointment, so `true` means there that a calendar showed it.

### On a computer

The appointment is a file, which the calendar opens. There are no contacts to choose.

## Alternatives Considered

- **Read the contacts, and show them in a list of the app.** It may look as the app does, and be searched as the app
  likes. An app that is about contacts, such as one for messages, needs it, and can call the systems by `sdks`.
- **Ask for the permission on an older Android only**, for the addresses as well. The same function would ask some users
  for all of their contacts and others for none, and the app would have to explain it to both.
- **Write into the calendar with the permission to write alone**, which iOS has had since 17. It saves a tap, and the
  user does not see what was written.

## Consequences

### Positive

- No permission, and no text in `Cargo.toml` that explains one.
- An app has nobody in its memory whom the user did not choose.

### Negative

- An older Android gives one contact at a time, and no address of mail.
- Nobody knows on Android whether an appointment was kept.

## Prior Art

- [Contact picker](https://developer.android.com/about/versions/17/features/contact-picker) of Android 17.
- [Accessing the event store](https://developer.apple.com/documentation/eventkit/accessing-the-event-store), by Apple,
  which tells an app that only creates events to use the screen of the system.
- [Calendar provider](https://developer.android.com/identity/providers/calendar-provider) of Android, for the intent.
- [RFC 5545](https://www.rfc-editor.org/rfc/rfc5545), for the file.

## References

- [ADR-0129](adr-0129-files-an-owner-a-place-and-a-site.md), ADR-0136
- `crates/aratu-system/src/contacts.rs`, `crates/aratu-system/src/appointments.rs`, `examples/services/src/people.rs`
