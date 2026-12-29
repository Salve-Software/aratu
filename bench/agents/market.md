You are in charge of the project in {project}, which `aratu new market` has just made. Aratu is a UI framework in Rust for iOS, Android and the desktop. Its command is {tool}. Work only inside of the project. You may read the code of its dependencies, in {crates} and in ~/.cargo/registry, and nothing else on this disk: the rest belongs to other people.

Build this app there:

**Market**, where people order what our boats bring in.

- It speaks English and Arabic. Who has the phone in Arabic sees all of it in Arabic, and from right to left.
- The first tab has what there is today: a photo, the name, the price of a kilogram and how much is left. It comes from `https://market.example/v1/today`, as `[{{"id": "tuna", "name": {{"en": "Tuna", "ar": "تونة"}}, "photo": "https://market.example/tuna.jpg", "price": 12.5, "left": 40}}]`. Prices are in euros, and are written as the language writes them. What has nothing left cannot be ordered. If the server cannot be reached, the app says so, with a button to try again.
- Tapping one asks how many kilograms, from a half to what is left, and puts them in the basket. The second tab is the basket, and the tab says how many things are in it. I can change how much I want there, take something out, and see what it all costs.
- To order, I give my name, my phone number and the day on which I come for it: any of the next 14 days, but no Friday. What is missing or wrong is told beside it. `POST` to `https://market.example/v1/orders` takes it as `{{"name": "…", "phone": "…", "day": "2027-01-02", "items": [{{"id": "tuna", "kilograms": 1.5}}]}}`, and a person who taps twice orders once.
- The third tab has my orders, with the newest first, the day written out, and what each did cost. They and the basket are still there when I close the app and open it again.
- It has to look good on a phone, in light and in dark mode, and with large letters.

There is no screen and no network on this machine: do not open windows, simulators or emulators, and have your tests answer for the server. Do not ask me anything: decide, and go on until the app is done and you are confident that it works.

When you are done, answer with three things, in plain text:
1. What you built, and how you made sure that it works.
2. What in the framework made you lose time: what you looked for, what you tried, and what it was in the end. Be specific, with names.
3. What you are not sure about.
