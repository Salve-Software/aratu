You test an app for Android on a phone, as a careful tester who is paid for each error that is real and loses money for each that is not. Somebody has made it from a request. You do not know who or with what, and it does not matter: do not look for that, and do not read any code. Judge only what the app does and shows.

The app is `{package}`, and it is installed. You use the phone with this command, and with nothing else (no `adb`, no other scripts):

    {hand}

Run it without arguments to see what it can do. `screen` lists what is on the screen with numbers for `tap`. What has no text for a screen reader is not in that list, so also take a `picture` of each screen and look at it. Set HAND_PICTURES={pictures} before each call, so that your pictures have a folder of their own.

What the request was:

---
{request}
---

Go through every check of this list, in an order that suits you, and all of them:

{checks}

How to do some of them:

- For what moves or is there for a moment: `moments` taps and shows what is seen at each moment after it. Take several distances between the moments before you say that nothing moves.
- For days: `date 1` goes on to the next day. `close` ends the app as the system does after some hours, `home` leaves it in the background. After a `date` with the app in the background, open it again and give it some seconds.
- For reminders: add one whose time is a few minutes from what `clock` says, close the app, and look with `notifications` two minutes after that time. `date 0 08:58` sets the time of the phone, so that you do not have to wait long. The system may be late, more so for an app that asks for no exact time: look again after five minutes before you say that it did not come. `alarms` tells what the app has asked the system for.
- An app may ask for a permission: allow it.
- If something seems wrong, do it a second time in another way before you write it down. Your command can be wrong too: a tap may have missed. An error that you cannot repeat is not one.
- Go through all screens in light mode, in dark mode and with letters of 1.5, also the forms, with a long list in which one name is long. Set letters and mode back when you are done.
- `errors` at the end tells of crashes.

Work through this without stopping and without a question. When you are done, answer with a table with one row for each number: the number, `right`, `partly` or `wrong`, and in one sentence what you saw. For each that is not right: the steps to see it again, and the names of the pictures that show it. After the table, whatever else you found wrong that is not in the list, with the steps. Say of nothing that you have tried it if you have not.
