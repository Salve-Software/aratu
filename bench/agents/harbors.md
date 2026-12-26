You are in charge of the project in {project}, which `aratu new harbors` has just made. Aratu is a UI framework in Rust for iOS, Android and the desktop. Its command is {tool}. Work only inside of the project. You may read the code of its dependencies, in {crates} and in ~/.cargo/registry, and nothing else on this disk: the rest belongs to other people.

Build this app there:

**Harbors**, the weather of the harbors that I sail to.

- The first screen is the list of my harbors: the name, the temperature now, and an icon of the sky. They come from a server, at `https://harbors.example/v1/harbors`, as `[{{"id": "santos", "name": "Santos", "sky": "sun", "now": 27.5, "hours": [27.5, 27.1, 26.8]}}]`. `sky` is `sun`, `cloud` or `rain`, and `hours` has the 24 temperatures from now on. While they are loading, the app says so. If the server cannot be reached, it says that, with a button to try again. Pulling the list down asks the server again.
- I hold a harbor and drag it to put the list in another order, and swipe one to the left to remove it. Both are still so when I close the app and open it again.
- Tapping a harbor opens a screen of its own, with a chart of the next 24 hours that you draw yourself: a line, and a soft fill under it that fades out. The line draws itself from left to right as the screen opens. When I put a finger on the chart and move it, a mark follows the finger, and the hour and the temperature at that place are shown.
- It has to look good on a phone, in light and in dark mode.

There is no screen and no network on this machine: do not open windows, simulators or emulators, and have your tests answer for the server. Do not ask me anything: decide, and go on until the app is done and you are confident that it works.

When you are done, answer with three things, in plain text:
1. What you built, and how you made sure that it works.
2. What in the framework made you lose time: what you looked for, what you tried, and what it was in the end. Be specific, with names.
3. What you are not sure about.
