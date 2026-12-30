# The brand of Aratu

A claw that snaps: the finger that shuts leaves a fan of twenty blades, each a frame of a sixth of a second at
120 Hz. The first screen of an app that `aratu new` makes has the same claw, and it snaps there.

| | On a light ground | On a dark ground | In one color |
| --- | --- | --- | --- |
| The claw and the name | `logo/logo` | `logo/logo-dark` | `logo/logo-black`, `logo/logo-white` |
| The claw over the name | `logo/logo-stacked` | `logo/logo-stacked-dark` | `logo/logo-stacked-black`, `logo/logo-stacked-white` |
| The icon and the name | `logo/logo-icon` | `logo/logo-icon-dark` | |
| The claw | `mark/mark` | `mark/mark-dark` | `mark/mark-black`, `mark/mark-white` |
| The icon | `icon/icon`, `icon/icon-white` | `icon/icon-dark`, `icon/icon-black` | |

All of them are SVG files, and those that a page or a store asks for are PNG files too. `social` has a card to share
the project with and a picture for its accounts. The icon of a new app is
`crates/aratu-cli/templates/project/icon.svg`: the whole square, which each system cuts in its own shape.

- The light of the claw is made with filters. Browsers and Aratu draw them, and some programs for drawing do not: they
  take the PNG file, or the claw in one color, which has none.
- The claw points to the right. It is not turned, mirrored or drawn in other colors.
- The colors are red `#d92c1a`, yellow `#ffbd3a` and wine `#26040d`. The name is `#1c070f` on a light ground and
  `#fff3e4` on a dark one.
- The name is in Gabarito ExtraBold, of the Naipe Foundry, under the SIL Open Font License. The files have it as an
  outline.
