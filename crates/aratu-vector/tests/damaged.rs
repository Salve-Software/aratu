//! A damaged SVG is refused or drawn in part: it never panics nor takes long.

use aratu_damage::read_damaged_text;
use aratu_vector::{Drawing, Rasterizer};

const EVERYTHING: &str = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none">
  <style>/* a */ @media print { .sun { fill: red } } .line { stroke: #f00; stroke-width: 2 }
    circle.sun, #none { fill: url(#light) }</style>
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1" spreadMethod="reflect">
      <stop offset="0" stop-color="#14948a" stop-opacity=".5"/><stop offset="100%" stop-color="blue"/>
    </linearGradient>
    <radialGradient id="light" cx="12" cy="12" r="8" fx="10" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="white"/><stop offset="1" stop-color="rgb(255, 128, 0)"/>
    </radialGradient>
    <clipPath id="round" clip-path="url(#left)"><circle cx="12" cy="12" r="9"/></clipPath>
    <clipPath id="left"><rect x="2" width="10" height="24" transform="rotate(3)"/></clipPath>
    <clipPath id="half" clipPathUnits="objectBoundingBox"><path d="M0 0h.5v1H0z"/></clipPath>
    <mask id="hole" maskContentUnits="objectBoundingBox" x="-20%" width="1.4">
      <rect width="1" height="1" fill="url(#sky)"/><circle cx=".5" cy=".5" r=".2"/></mask>
    <mask id="soft" maskUnits="userSpaceOnUse" x="1" y="1" width="20" height="90%"
      style="mask-type:alpha"><path d="M0 0h20v20z" mask="url(#hole)" opacity=".5"/></mask>
    <symbol id="leaf" viewBox="0 0 8 8"><path d="M0 0c4 0 8 4 8 8-4 0-8-4-8-8z"/></symbol>
  </defs>
  <rect width="24" height="24" rx="3" fill="url(#sky)"/>
  <circle class="sun" cx="12" cy="12" r="5"/>
  <g class="line" transform="translate(2 1) rotate(45, 12, 12) scale(.8)" stroke-linejoin="round">
    <path d="M2 2h20v20H2Z M4 4q8 2 8 8t8 8 M5 9a3 5 30 1 0 6-6A2 2 0 0 1 9 9" fill-rule="evenodd"/>
    <polyline points="1,1 5,9 9,1" stroke-linecap="square" stroke-miterlimit="8"/>
    <polygon points="0 0 8 0 8 4" opacity=".4"/>
    <ellipse cx="5" cy="5" rx="4" ry="2" stroke-opacity="50%"/>
    <line x1="1" y1="1" x2="9" y2="1" stroke-dasharray="2,1 .5" stroke-dashoffset="-3"/>
  </g>
  <g clip-path="url(#round)" opacity=".7"><use href="#leaf" fill="navy"/>
    <path d="M3 3h9l4 9z" clip-path="url(#half)" mask="url(#soft)"/></g>
  <svg x="5%" width="60%" height="9" viewBox="0 0 4 4"><circle r="50%" fill="hsla(9 9% 9%/.5)"/></svg>
  <circle cx="17" cy="7" r="5" stroke="red" mask="url(#hole)"/>
  <use href="#leaf" x="4" y="4" width="6" height="6" fill="green"/>
</svg>"##;

#[test]
fn a_damaged_drawing_is_painted_or_refused() {
    let whole = Drawing::parse(EVERYTHING).expect("a drawing");
    assert_eq!((whole.items.len(), whole.gradients.len()), (11, 2));
    read_damaged_text(EVERYTHING, |copy| {
        let Some(drawing) = Drawing::parse(copy) else {
            return;
        };
        assert_eq!(drawing.paint([32, 24]).len(), 32 * 24 * 4);
        let mut rasterizer = Rasterizer::default();
        if let Some(mask) = drawing.cover([0.0; 2], [32.0, 24.0], 256, &mut rasterizer) {
            assert_eq!(mask.texels.len(), (mask.width * mask.height) as usize);
        }
    });
}
