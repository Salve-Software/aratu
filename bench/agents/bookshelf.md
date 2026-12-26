You are in charge of the project in {project}, which `aratu new bookshelf` has just made. Aratu is a UI framework in Rust for iOS, Android and the desktop. Its command is {tool}. Work only inside of the project. You may read the code of its dependencies, in {crates} and in ~/.cargo/registry, and nothing else on this disk: the rest belongs to other people.

Build this app there:

**Bookshelf**, to keep track of the books I read.

- The first screen is the list of my books: the title, the author, and how far I am (page 120 of 340). Books that I finished look different from the others, and a switch hides them.
- A button opens a form to add a book, with its title, author and number of pages. It cannot be saved without a title, and the pages have to be a number above zero. Tell me what is wrong next to the field.
- Tapping a book opens a screen of its own. There I can change the page that I am on, mark the book as finished, edit what the form asked, and delete it, after a question whether I am sure.
- Everything is still there when I close the app and open it again.
- It has to look good on a phone, in light and in dark mode.

There is no screen on this machine, so do not open windows, simulators or emulators. Do not ask me anything: decide, and go on until the app is done and you are confident that it works.

When you are done, answer with three things, in plain text:
1. What you built, and how you made sure that it works.
2. What in the framework made you lose time: what you looked for, what you tried, and what it was in the end. Be specific, with names.
3. What you are not sure about.
