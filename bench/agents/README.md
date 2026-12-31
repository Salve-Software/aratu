# Apps written by coding agents

How well does a coding agent write an app in Aratu, when it knows nothing of it? The results are in
`docs/benchmarks/`, and the reasons in ADR-0118.

```sh
python3 bench/agents/start.py /tmp/agents one bookshelf
```

makes a new project with what a user of Aratu has, builds it once, and prints the request. Give that
to a new agent, and nothing else: it must not see this repository. When it is done:

```sh
python3 bench/agents/report.py /tmp/agents/one <transcript.jsonl>
```

A second run, `two`, begins in some seconds. Another version of Aratu needs a folder of its own.

There are five requests:

- `bookshelf`: a list, a form, and what is kept on the disk.
- `harbors`: a server, gestures, and a chart that is drawn by hand.
- `habits`: tabs, the days of a month, reminders, and a ring that moves.
- `crew`: conversations over a socket, what is on its way or has failed, and a list that keeps its
  place.
- `market`: two languages, one of them from right to left, numbers and prices, a basket, and an order
  that is sent once.

It tells how long the agent took, how much it read, how often it compiled and what the compiler said.
The transcript has a line of JSON for each message, with the names of the tools that the agent used:
`steps_of` in `report.py` reads those of one agent, and others need another one. Read what it says that
made it lose time, look at its pictures, and use its app: the numbers do not tell whether it is good.

## Another framework

```sh
python3 bench/agents/start.py /tmp/agents native habits react-native
```

makes a project of Expo, as `create-expo-app` does, and prints the same request. With `compose` it is one of
Google's `android create`, and with `flutter` one of `flutter create`: both have to be in the `PATH`. Their users
begin there, with the libraries and the tests that it comes with. `report.py` tells nothing of what they compiled.

## What is wrong in the finished app

Minutes say little if the app is wrong. `checks/habits.md` was written from the request before there was any app.
Another agent goes through it on a phone, and is not told whose app it is:

```sh
python3 bench/agents/test.py habits com.example.habits /tmp/pictures
```

prints what to ask of it. It uses the phone by `hand/hand.py`, as a person does: it taps, swipes, writes, looks at
the screen, goes on to the next day, closes the app and waits for a reminder. `python3 bench/agents/hand/hand.py`
says how. Build all apps for release, give them one package, and put one on the phone at a time, as if nothing had
been there. Then do again by hand what the agent reports: an error counts once you have seen it.

## Mistakes

```sh
python3 bench/agents/mistakes.py ask /tmp/mistakes
python3 bench/agents/mistakes.py check /tmp/mistakes
```

The first writes the screens of `mistakes/`, none of which compiles, each beside what the compiler says
of it, and prints the request. The second tells which ones compile after the agent has changed them. Read
those too: that it compiles does not say that it is right.

## When

Measure after each change of the interface, of the documentation or of `aratu new`, with the same
request and the same model, and one agent more for what it was not made for. One run varies by
minutes.
