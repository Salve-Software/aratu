# ADR-0141: Charts That Are Right as They Are Written

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

What was spent, how somebody slept, how warm it will be: half of the apps that somebody asks for have a chart in
them. On a `canvas` one line of values takes 70 lines of code. Each time the steps of its scale, the labels, the
finger that reads a value and the words for a screen reader are made anew, or left out. Letters of twice the
size, a phone of 320 points and a language from right to left are easy to forget.

Swift Charts has most of that, for iPhones. On Android there is none in the system.

## Decision

### An app says what it has, and the chart does the rest

`aratu-charts`, behind the feature `charts`, takes the items of the app as they are and closures over them:

```rust
chart(days, |day| day.date).bars("Steps", |day| day.steps).level("Goal", 8_000.0)
```

There are four more: `donut_chart` and `share_bar` for parts of a whole, `bar_list` for bars that lie, and
`sparkline` for a row of a list. No scale, axis, legend or color has to be named. What an app may say is what
only it knows: how a value is written, a color that means something, a goal.

### Each kind of place has steps of its own

A `Date`, a `Moment`, a number and a name are different types, so a chart knows what is under it. The labels go
from the closest to those farthest apart, days, weeks, months, years, until none is nearer than 8 points to the
next one, by the letters of the user. The value labels are 1, 2, 2.5 or 5 times a power of ten. Cents are only
written where a step has some.

Bars are as far from each other as the least distance in the data, so that a day without one leaves its room.
Those that are 28 days or more apart are months, which are all as wide. Items of one day or one name add up:
a list of expenses is a chart of days as it is.

What has a length begins at zero. So does a line whose values are no farther from zero than they are from each
other.

### Names stand at the ends of lines

If they have room there, and none is moved by more than three quarters of a row. Otherwise, and for bars, they
stand above in rows, with a mark before them.

### Eight colors by measure

They were searched for by the distance in OKLab, as seen with all cones and without each of the three kinds, on
the ground of the theme, light and dark. Black and white are 1 apart there, and the nearest two of a list are 0.16
for who has all cones and 0.07 for who lacks one kind. The accent of the theme is the first. If an app has another
accent, a color that is too near to it is left out. A test measures all of that. After eight there is a gray, and
a ring has seven parts and the rest.

### A finger reads without taking the page

It reads once it was held for 0.15 seconds, goes sideways, or taps. One that goes down scrolls the page. What it
reads are elements over the canvas, moved by signals: nothing is drawn or described again. The bubble is beside
the mark on the side with more room, and never under the finger. With `.selected(signal)` the page tells it.

### A line of many points is drawn as what it covers

Where there are more points than columns of pixels, the chart keeps how high and how low the line is in each
column. The outline of what a round pen draws through all of them is filled. A stroke through as many as 4 points
of each column took 2.6 times as long.

`.visible(30)` shows a part. An empty scroll lies over the canvas, so that it is thrown and stopped as a list
is, and the canvas follows its position.

### Values go to where they are now

A line comes from its side once, bars grow, and a changed value goes from where it is on the screen, also if it
was still on its way. The scale goes with them. Rows are known again by their place or their name. For who asked
for less motion all is there at once, and of more than 2,000 rows only the scale moves.

In a list only the charts that come with it do so. One in a row that somebody scrolls to is there at once, and
so are the values of another item that the row is given (ADR-0090).

### Time runs as the language is read

From right to left the first day is at the right, and the values are beside it. Swift Charts does so by itself,
which a chart drawn with it on macOS 26.6 showed, and Datawrapper decided the same for all of its charts.

### A clip at whole pixels has no layer

`Canvas::clip` drew what is in it on a layer of its own. A box whose sides are at whole pixels only bounds what
is painted. A frame of a line that comes takes 316,000 instructions instead of 1,476,000. This holds for every
canvas.

## Alternatives Considered

- **The charts of the systems in a `native` element.** There are none on Android.
- **Marks of their own as in Swift Charts**, `LineMark(x:y:)` for each item in a builder. It can say more, and
  has to say more: the unit of a bar, the field of a color.
- **One function for each kind**, `line_chart` and `bar_chart`, as in most libraries for the web. Bars with a line
  in them would be a third.
- **A bubble that is drawn on the canvas.** Each move would paint again what is under it.
- **The first, the lowest, the highest and the last point of each column**, as M4 has it. It covers the same
  pixels, but its lines go up and down over each other: 5.5 ms for a frame in which 100,000 values change, of
  which most was the stroke. The outline takes 1.8 ms for all of it.
- **Rotated labels under many names.** They are hard to read on a phone. Names go over two lines, then every second
  one is left out, and `bar_list` has room for all of them.
- **An own color for each part of a list of bars.** Their names are beside them, so it would say nothing.

## Consequences

A frame on a MacBook M4, in a test without a window, 326 by 220 points at 3 pixels each:

| | Median | 99% | Instructions |
| --- | ---: | ---: | ---: |
| Opens, 7 bars | 119 µs | 168 µs | 1,702,000 |
| At rest | 0 | 0 | 0 |
| Read by a finger, 7 bars | 1 µs | 14 µs | 23,000 |
| Read by a finger, 100,000 points | 6 µs | 41 µs | 131,000 |
| All values of 3 lines of 30 change | 242 µs | 272 µs | 4,739,000 |
| Two lines dragged, 30 of 365 days seen | 421 µs | 726 µs | 6,842,000 |
| 100,000 points dragged, half of them seen | 900 µs | 1.1 ms | 19,903,000 |

In the simulator of an iPhone the main thread is busy for 2.4 ms in the median frame of a year that is dragged, a
third of it for the surface that Core Animation shows, and for 0.13 ms while a chart is read. In the emulator of a
Pixel 10 the thread of the app takes about 1 ms for a frame that is dragged, and the one that draws 2.5 ms.

- **An app without a chart is as large as it was.** A line chart and a ring add 265 KB to one for Android and 282 KB
  to one for iOS, which have 4.0 and 3.8 MB. A third chart, of other items, adds 5 KB.
- **Labels of values and places are a random test**: 4,000 charts, of 250 to 760 points and letters from 0.85 to
  twice the size, have none that is on another or cut.
- **Letters of twice the size leave little room** beside money on a phone of 320 points. Values that would take
  more than 45% of the width are left out, and the bubble tells them.
- **A chart takes the taps that are on it**, also in a card that has an `on_tap`. `.hit_test(HitTest::Nothing)`
  gives them back, and nothing is read then.
- **There is one scale for values.** Two in one chart make lines cross where nothing meets. Two charts, one under
  the other, are the way.
- **A screen reader hears the highest, the lowest and the last value, and goes from item to item.** The sound that
  VoiceOver makes of a chart needs an `AXChart`, which there is not yet.
- Bubbles, candles and heat are missing.

## Prior Art

- [Swift Charts](https://developer.apple.com/documentation/charts/chart): a scale, a legend and labels that nobody
  asks for. [`chartXVisibleDomain`](https://developer.apple.com/documentation/swiftui/view/chartxvisibledomain(length:))
  and [`chartXSelection`](https://developer.apple.com/documentation/swiftui/view/chartxselection(value:)) are
  `visible` and `selected` here, by items instead of by lengths and values.
- [Recharts](https://recharts.github.io/en-US/api/LineChart/), [Vico](https://github.com/patrykandpatrick/vico),
  [fl_chart](https://github.com/imaNNeo/fl_chart) and
  [Victory Native](https://github.com/FormidableLabs/victory-native-xl): how the web, Compose, Flutter and React
  Native ask for a chart. [`BarList`](https://www.tremor.so/docs/visualizations/bar-list) of Tremor is where the
  name comes from. Its labels are inside of the bars, and here they are over them.
- [Nice Numbers for Graph Labels](https://github.com/erich666/GraphicsGems/blob/master/gems/Label.c), by Paul
  Heckbert, 1990: round steps from below the values to above them. Here 2.5 is one of them, and there are never
  more steps than have room.
- [M4: A Visualization-Oriented Time Series Data Aggregation](https://www.vldb.org/pvldb/vol7/p797-jugel.pdf), by
  U. Jugel, Z. Jerzak, G. Hackenbroich and V. Markl, 2014: as much of a line as its columns of pixels show.
- [A Physiologically-based Model for Simulation of Color Vision
  Deficiency](https://www.inf.ufrgs.br/~oliveira/pubs_files/CVD_Simulation/CVD_Simulation.html), by G. M. Machado,
  M. M. Oliveira and L. A. F. Fernandes, 2009, and [Oklab](https://bottosson.github.io/posts/oklab/), by Björn
  Ottosson, 2020: how the colors were measured.
- [Right-to-left visualizations](https://www.datawrapper.de/blog/right-to-left-visualizations) of Datawrapper, and
  [Right to left](https://developer.apple.com/design/human-interface-guidelines/right-to-left) of Apple, by which
  what goes forward goes as the language is read.
- [`AXChart`](https://developer.apple.com/documentation/accessibility/axchart): what is missing for the sound.

## References

- [ADR-0051](adr-0051-text-as-large-as-the-user-asks.md), [ADR-0085](adr-0085-drawings-by-the-app.md),
  [ADR-0090](adr-0090-rows-used-again-by-their-kind.md)
- `crates/aratu-charts`, `crates/aratu-ui/src/canvas.rs`
- `examples/samples/src/samples/spending.rs`, `sleep.rs` and `weather.rs`, which `aratu docs` prints
