You are in charge of the project in {project}, which `aratu new crew` has just made. Aratu is a UI framework in Rust for iOS, Android and the desktop. Its command is {tool}. Work only inside of the project. You may read the code of its dependencies, in {crates} and in ~/.cargo/registry, and nothing else on this disk: the rest belongs to other people.

Build this app there:

**Crew**, where the people of my boat talk to each other.

- The first screen has the conversations: the name, the last message, when it came, and how many I have not read. The one with the newest message is at the top, and goes there with a movement when one comes. They come from `https://crew.example/v1/conversations`, as `[{{"id": "deck", "name": "Deck", "unread": 2, "last": {{"id": 7, "from": "Ana", "text": "Fenders are out", "at": "2026-12-26T18:04:00Z"}}}}]`.
- Tapping one opens it. The messages, from `https://crew.example/v1/conversations/deck/messages` in the same form as `last`, oldest first, are bubbles: mine at the right, those of the others at the left with their names. The newest is in sight as it opens. New ones come over a socket at `wss://crew.example/v1/live`, as `{{"conversation": "deck", "message": {{…}}}}`. If I have scrolled up to read, a new one does not move what I read, and a small button says that there are new ones and takes me there.
- I write at the bottom, over the keyboard. What I send is there at once, looks as on its way, and then as sent. `POST` to the address of the messages takes `{{"text": "…"}}`. If that fails, it says so, and a tap tries again. I am `Bea`.
- I hold a message to copy it or, if it is mine, to delete it.
- What I read last is there when I open the app with no network, and it says that there is none.
- It has to look good on a phone, in light and in dark mode.

There is no screen and no network on this machine: do not open windows, simulators or emulators, and have your tests answer for the server. Do not ask me anything: decide, and go on until the app is done and you are confident that it works.

When you are done, answer with three things, in plain text:
1. What you built, and how you made sure that it works.
2. What in the framework made you lose time: what you looked for, what you tried, and what it was in the end. Be specific, with names.
3. What you are not sure about.
