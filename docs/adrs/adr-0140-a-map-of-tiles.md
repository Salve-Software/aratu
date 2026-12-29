# ADR-0140: A Map of Tiles

**Status:** Accepted
**Date:** 2026-12-28, amended 2026-12-29
**Version:** 1.1

---

## Context

Where it is, how to get there and what is around are in every third app that somebody asks for, and Aratu
had no map. The one of Apple is free on an iPhone. That of Google wants a key, the services of Google on the
phone, and a library of its own. They look different, are told things in different ways, and are views of the
system: a pin of the app is not over them in the same frame, and a test without a window sees nothing.

Most other maps come as images, in squares of 256 points, from a server that the app chooses. For each zoom
there are four times as many.

## Decision

### Aratu draws the map, and somebody else makes it

`map(tiles, camera)`, in `aratu-maps` behind the feature `maps`, shows images from `Tiles::url`, or from a
function of the app. It has no address in it and asks nobody for anything by itself. The app says where the
images are, for which zooms, and what has to be written in the corner.

`MapCamera` is a signal of a place, a zoom and a bearing. A finger changes it, and so does the app.

### All tiles of a zoom are in one element, which is all that moves

A sheet has the tiles of a zoom by whole numbers from one of them, and is moved, scaled and turned as one. A
frame of a map that is dragged sets a transform and describes no element. With several sheets for a zoom, or
with each tile at its own place, there were lines between them. The origin changes after 16 tiles, as places
from the corner of the earth are rough in 32 bits.

### All of a map goes by the same whole pixels

Tiles, lines and pins have their places from one point near the middle, and that point is put on a whole pixel
(version 1.1). So a map at rest is as sharp as its images, and what lies on it does not tremble. Each was
rounded by itself before: a pin was a pixel off its place in every third frame of a map that was dragged, and
the painter of Android took it for something that goes its own way. A frame with a hundred pins took it 2.66
million instructions, and takes 0.43.

### Two pictures side by side leave no pixel to nobody

A tile that ends in the middle of a pixel shares it with the next one. If each covers it by half, what is
below shows through by a quarter, as a line around every tile. So the edges of a picture are sharp: a pixel
belongs to the one that its center is in, and both work that out from the same numbers. The renderer for the
processor did not, and on macOS Core Animation did not. Each backend has a test for it now.

### A place without its tile shows what there is of others

Until a tile is there, the four of the next zoom stand in for it, and under them those of farther zooms. The
ones four zooms below, one or two for a screen, are asked for first and as far as 1,500 points around. Once
each place has its own tile the others go, and are found in the memory if the zoom goes back.

### No tile that a map flies over, and none twice

While a map moves by itself, a tile is asked for only if it is still seen a quarter of a second later, and
those of the place where it ends come at once. An image whose element is scaled was decoded again for its new
size, and was asked for again if it was still on its way. Now one with all the pixels of its file serves every
larger size, and one request serves all sizes of an address. Both hold for all images, not only for maps.

### A pin is an element

It keeps its size, is tapped, and tells a screen reader what it is. Pins have their places from a point near
the middle, and a map that is dragged moves that point. Only the ones near what is seen are made.

`in_clusters` has one element stand for those that would lie on each other. The clusters of all zooms are
worked out once, on another thread: those of the nearest zoom from the pins, and of each farther one from the
clusters before it, so that one that opens has in it what it stood for.

### Lines and areas are drawn by the processor, in cells

They have to be as wide at any zoom, so they are drawn again as the map comes to a rest. Another thread does
that in cells of 96 points. One with nothing in it has no picture, and those that are filled have one of a
pixel. A map that is dragged asks only for the cells that are new.

### The way to another place shows both

`go_to` rises, goes across and comes down, on the curve that has the least to see go by. The time is by its
length, from 0.35 to 2.5 seconds. For a user who asked for less motion it is there at once.

### Fingers do what they do on other maps

One drags and throws. Two zoom and turn around what is between them, and turn only from 0.2 radians on. Two
quick taps bring the map nearer, a tap of two fingers takes it farther, and a second tap that is held zooms as
the finger goes down and up. `Touch` has `taps` for that. A screen reader calls it a map, in the language of
the user, and its steps zoom.

### The way there is not ours

`open_way_to(place)` opens the app for maps of the phone, which knows the streets and the traffic.

## Alternatives Considered

- **The maps of the system as native views**, MapKit and that of Google. Two maps, two ways to say things, a
  key, and nothing in a test. An app that needs traffic or streets from the ground can still put one in a
  `native` element.
- **MapLibre Native**, which draws vectors. It is a renderer of its own beside the one of Aratu, in C++, and
  its pins are not elements.
- **Vectors from the start.** They follow the colors of the app, their names stay upright, and one tile
  serves several zooms. It takes a reader for the format, a part of the style language of these maps, lines and
  areas cut into triangles, and names that are placed so that none is on another. The first is a day, the last
  is most of the work. The camera, the gestures, the pins and the choice of tiles are the same for both.
- **A `scroll` that goes both ways, in a zoomable view.** It has no bearing, and at the zoom of a street the
  earth is 67 million points wide.
- **One picture for all lines and areas.** It was the first version. For a way over the screen of an iPhone it
  had 29.6 MB, twice while the next one was drawn, and took 2.2 ms. In cells it has 3 MB and takes 0.9 ms.
- **Tiles that overlap by a pixel**, as a remedy for the lines between them. It shows on what is clear, and at
  the corners.

## Consequences

A frame on a MacBook M4, in a test without a window, 390 by 844 points at 3 pixels each:

| | Median | 99% | Instructions |
| --- | ---: | ---: | ---: |
| At rest | 0 | 0 | 0 |
| Dragged | 3.4 µs | 31 µs | 38,000 |
| Dragged, with 20 pins | 2.9 µs | 18 µs | 45,000 |
| Dragged, with 10,000 pins in clusters | 7.4 µs | 56 µs | 220,000 |
| Zoomed by a twentieth of a level | 3.0 µs | 291 µs | 187,000 |
| On the way to a place 490 km away | 2.4 µs | 40 µs | 80,000 |

In the simulator of an iPhone the main thread is busy for 0.2 to 0.4 ms in the median frame of a drag, with
images of 512 pixels. In the emulator of a Pixel 10 the thread of the app takes 0.4 ms for each frame, and the
one that draws 1.2 ms. No line shows between tiles on either, at six zooms and bearings, nor between the cells
of a zone.

- 10,000 pins are clusters after 18 ms, and 100,000 after 0.3 seconds, on another thread. Without `in_clusters`,
  a map that shows 10,000 of them at once takes 23 ms to make them.
- A process with a map of images of 512 pixels has 55 to 60 MB after a way through twelve zooms. Of these 16
  are images that went out of sight.
- **A map adds 172 KB** to an app for Android and 183 KB to one for iOS, built with `--profile ship`. An app
  without one has 7 KB more, all of it for what images do since: one request for an address, and one decode for
  an image that is whole.
- **An app needs somebody who makes a map**, and most of them want to be paid. The cache of the system keeps an
  image as long as the answer of the server says. There is no way to keep a town for later, without a network.
- **The names on the images are in one language, and turn with the map.**
- **The earth is flat, and north is at the top of the images.** There are no buildings to look at from aside.

## Prior Art

- [Smooth and efficient zooming and panning](https://www.win.tue.nl/~vanwijk/zoompan.pdf), by J. J. van Wijk
  and W. A. A. Nuij, 2003: the way of `go_to`. How much it rises for what it goes across, 1.42, is what the
  people in their test chose, as
  [MapLibre](https://maplibre.org/maplibre-gl-js/docs/API/type-aliases/FlyToOptions/) has it too. The time is
  our own.
- [Slippy map tilenames](https://wiki.openstreetmap.org/wiki/Slippy_map_tilenames): the projection and the
  numbers of the tiles, which all of these servers share.
- [GridLayer](https://github.com/Leaflet/Leaflet/blob/main/src/layer/tile/GridLayer.js) of Leaflet: tiles of
  other zooms stay until those of this one are there. Here some are also asked for only to stand in.
- [Space between tiles on fractional zoom levels](https://github.com/Leaflet/Leaflet/issues/3575), an issue of
  Leaflet since 2015: where the lines come from in a browser, and what was tried against them.
- [Leaflet.markercluster](https://leafletjs.com/2012/08/20/guest-post-markerclusterer-0-1-released.html), by
  Dave Leaver, 2012: clusters from the nearest zoom on, each made of those before it.
- [Reentrant Polygon Clipping](https://en.wikipedia.org/wiki/Sutherland%E2%80%93Hodgman_algorithm), by I. E.
  Sutherland and G. W. Hodgman, 1974, and the
  [algorithm](https://en.wikipedia.org/wiki/Liang%E2%80%93Barsky_algorithm) of Y.-D. Liang and B. A. Barsky,
  1984: how an area and a line are cut to a cell.
- [Controls and gestures](https://developers.google.com/maps/documentation/android-sdk/controls) of the maps of
  Google: the taps of one and of two fingers, and the second one that is held.
  [MapLibre](https://github.com/maplibre/maplibre-gl-js/blob/main/src/ui/handler/tap_drag_zoom.ts) zooms by one
  level in 128 pixels then, as here in 128 points.
- [Common intents](https://developer.android.com/guide/components/intents-common),
  [Maps URLs](https://developers.google.com/maps/documentation/urls/get-started) and
  [Adopting unified Maps URLs](https://developer.apple.com/documentation/mapkit/unified-map-urls): the
  addresses that open the app for maps. The ones in the last are for iOS 18.4 and later, so the older form is
  used.
- [Vector tile specification](https://github.com/mapbox/vector-tile-spec/tree/master/2.1): the alternative.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0028](adr-0028-scale-and-rotation-as-a-layer-transform.md),
  [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md),
  [ADR-0129](adr-0129-files-an-owner-a-place-and-a-site.md)
- `crates/aratu-maps`, `crates/aratu-geo`, `crates/aratu-raster/src/points.rs`,
  `crates/aratu-ui/src/host/pictures/downloads.rs`
- `examples/samples/src/samples/places.rs`, which `aratu docs places` prints
