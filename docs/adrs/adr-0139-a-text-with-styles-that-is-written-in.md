# ADR-0139: A Text With Styles That Is Written In

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

A note has a heading, a list and boxes to check. A mail has bold words and links. In a comment there is a name
that can be tapped. A `rich` text shows some of that (ADR-0063), but fields were only for plain letters.

A field here is drawn by Aratu, and a hidden one of the system is edited beside it (ADR-0026, ADR-0041). That one
brings the keyboard, corrections, dictation and input methods. `UITextView` can hold styles too, and `EditText` some
of them, but neither has lists with boxes, and each has rules of its own for what comes after a heading.

## Decision

### The system edits letters, and the styles are ours

The hidden field gets the plain text. What it gives back is compared with the text before: one part was replaced
by another. Corrections, dictation and what an input method composes are such parts. All of them work as in a plain
field, and take the styles around them.

What needs the styles does not go to the hidden field. Copy, cut, paste, bold, italic, underline, undo and a press of
Delete at the very start may come from the menu, the keys or a gesture of the system. The field gets them as keys, such
as Command and B. On an iPhone the hidden view answers to these commands, and its undo manager only asks the app. On
Android the view and the connection of the input method pass them on.

### A text is a list of lines that are shared

`RichText` is a list of pointers to lines. A change makes new ones of the lines that it touches, and a new list. A step
back keeps the list as it was, so that 200 steps of a long note are 200 lists of pointers. The lines that have to be
laid out again are found by comparing pointers.

What a line is, a heading or an item, belongs to the line and not to its letters. Numbers are counted as the list is
shown. A list inside of another is a level of the item, and not a list of its own.

### Each line is a paragraph of its own

`aratu-text` lays out a stack of them, each with its size, an indentation, room above it, a mark and a ground. For the
caret, the selection and what is in sight (ADR-0040) they are one paragraph. A letter that is typed lays out its line,
and only moves the others. The stack, and what the host does for such a text, are behind tables of functions that the
text itself puts there. The linker leaves them out of an app that has no such text.

### What is typed next

- It has the style of the letter before it, or the one that was chosen while nothing was selected. What is typed after
  a link or a name is not a part of it.
- Enter goes on with a list, and ends it in an empty item. After a heading it begins a plain line.
- Delete at the start of an item makes a plain line of it. Only the next press joins it to the line above.
- `- `, `# `, `[] ` and other signs of Markdown at the start of a line, `**bold**` inside of it, and an address with a
  blank after it become what they mean. One step back brings the letters back.
- An address that is pasted over words becomes their link.

### Kept as Markdown

A search in a database finds its words, and other apps can read it. What is written is read again as it was, which is
tried for each line: with a backslash only before what would begin something there, then before each sign, and last with
`<b>` in the place of stars, as inside of a word. `<u>` stands for what Markdown has no sign for, two blanks at the end
of a line keep two lines apart, and a name is a link: `[@Ana](mention:7)`. A table or an image of others is letters
here, and goes back as it came.

Stars and brackets are read by the rules of CommonMark, each of them once and without a call for what is in another one.
A comment comes from somebody else, and 30 KB of brackets that nobody closes would stop an app, or end it.

### Copied as HTML

The clipboard gets the letters, and the same as HTML, by which the styles come back also in the same app. What others
copy is read by its tags and by a few properties in `style`: weight, slant, lines under and through letters, and
whether blanks count. A text view of macOS copies RTF and no HTML. The system turns that into such a page, on both of
Apple's systems. `to_html` leaves out the address of a link that would run a script, since a site may show the page.

### A name is one letter, and a box is an element

The caret goes over `@Ana` in one step, and one press of Delete takes it whole. The system does not know that. If it
puts the caret inside of the name, the caret goes on to the end that it was moving to. Each box is an element for a
screen reader, after the text, with the words of its line and whether it is checked.

## Alternatives Considered

- **The text views of the systems**, as `native` elements. There would be two of them, with two looks and two sets of
  rules, and neither moves in the same frame as what is around it.
- **A tree of blocks**, as ProseMirror and Lexical have. It can hold tables, and quotes in lists. The caret has to go
  from block to block, and an input method sees only one of them.
- **Ranges over one string**, as `AttributedString` and Peritext have. Each letter moves all ranges after it, and a
  heading is a range that has to end where its line does.
- **A list of operations in JSON** to keep it, as Quill does. It can say everything, but a search does not find words
  that a style cuts in two, and no other app reads it.
- **Signs that stay in the text** and are only paler. Who does not know Markdown sees stars.

## Consequences

MacBook M4, `--release`, a test without a window at 3 pixels for each point, in a note with headings, lists, boxes and
a bold word in most of its lines. The median for one letter, until it is in the scene:

| Lines | In `rich_area` | In a plain `text_area` | Opens | Markdown read | Written |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 20 | 9 µs, 215,000 instructions | 3 µs, 81,000 | 0.2 ms | 0.01 ms | 0.02 ms |
| 200 | 12 µs, 267,000 | 5 µs, 121,000 | 0.3 ms | 0.1 ms | 0.2 ms |
| 2,000, 110 KB | 41 µs, 761,000 | 21 µs, 455,000 | 1.8 ms | 1.1 ms | 2.1 ms |
| 20,000, 1.1 MB | 318 µs, 5,670,000 | 174 µs, 3,737,000 | 17 ms | 11 ms | 21 ms |

The caret goes on by a letter in 3 µs, however long the text is. The field, its bar and what shows such a text are 231
KB of an app, with `--profile ship`. One that has none of it grew by 7 KB on Android, and by a page of 16 KB on an
iPhone.

- **124 of 125** are the examples for bold and slanted words in CommonMark that have one line and are read as it says.
  The other one has a picture.
- **A million random texts** go to Markdown and back without a change, and as many to HTML. After three million random
  steps in a field, with keys, corrections, an input method, pastes and undo, it shows what one shows that opens with
  its text.
- **Nobody stops an app with a comment.** 42 texts of 30 KB that are made to be slow, as brackets in brackets and tags
  that never end, take 20 ms at most to be read, written and read again.
- **Tests on the simulator of an iPhone and the emulator of a Pixel** use the menu, the keys, the clipboard, the undo of
  the system and a screen reader. No phone was held in a hand yet, and nobody dictated or wrote Japanese on one.
- **Keys copy and paste on Android** in all fields now, as Ctrl and C. They did nothing before.
- **A text that is written to the disk for each letter costs its whole length.** The table says what that is. In a note
  of a megabyte, that is for when the typing rests.
- There are no pictures and no tables in such a text, no alignment, and no colors or sizes that a user chooses. Headings
  of the levels 4 to 6 look as those of the third. A list begins with 1, and is at most six deep.
- Plain fields still have no undo for the keys of a keyboard on macOS and Android.
- Two people cannot write in one text at once.

## Prior Art

- [CommonMark](https://spec.commonmark.org/0.31.2/), 0.31.2, and
  [GitHub Flavored Markdown](https://github.github.com/gfm/): what signs mean, the boxes of items, and where an address
  ends. Here a line is a line: two of them beside each other are not one paragraph.
- [Delta](https://quilljs.com/docs/delta/) of Quill: what a line is belongs to its end, and not to its letters.
- [Peritext](https://www.inkandswitch.com/peritext/), by G. Litt, S. Lim, M. Kleppmann and P. van Hardenberg: bold
  words grow with what is typed at their end, and links do not. It is for texts that several people write at once.
- [react-native-enriched-html](https://docs.swmansion.com/react-native-enriched-html/api-reference/enriched-text-input):
  which styles an app asks a phone for, and that names are asked for with a sign. It has the text views of the systems
  under it, and HTML for its value.
- [Building rich SwiftUI text
  experiences](https://developer.apple.com/documentation/swiftui/building-rich-swiftui-text-experiences): the text and
  what is selected in it are in the hands of the app, as they are in `Editor`.
- [The `Mention` of Tiptap](https://github.com/ueberdosis/tiptap/blob/main/packages/extension-mention/src/mention.ts):
  a name in HTML is written as its `span` with `data-type` and `data-id`, for editors of the web to know it.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0040](adr-0040-only-what-is-near-sight-is-in-the-scene.md),
  [ADR-0041](adr-0041-selecting-text-by-touch.md), [ADR-0063](adr-0063-parts-of-a-text-set-apart.md)
- `crates/aratu-writing`, `crates/aratu-text/src/styled_lines`, `crates/aratu-ui/src/kept_text.rs`
- `crates/aratu-metal/src/uikit/editor/styled.rs`, `crates/aratu-android/java/dev/aratu/Editor.java`
- `examples/notes`, and `examples/samples/src/samples/comments.rs`, which `aratu docs` prints
