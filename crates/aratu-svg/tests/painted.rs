//! What an SVG says is painted, in its colors and as an icon.

use aratu_vector::Rasterizer;

fn painted(inside: &str) -> Vec<[u8; 4]> {
    painted_as_large_as(8, inside)
}

fn painted_as_large_as(side: u32, inside: &str) -> Vec<[u8; 4]> {
    let svg = format!("<svg viewBox='0 0 4 4'>{inside}</svg>");
    let drawing = aratu_svg::parse(&svg).expect("a drawing");
    let texels = drawing.paint([side; 2]);
    let texels = texels.chunks_exact(4);
    texels
        .map(|texel| texel.try_into().expect("four channels"))
        .collect()
}

fn at(texels: &[[u8; 4]], x: usize, y: usize) -> [u8; 4] {
    texels[y * 8 + x]
}

#[test]
fn shapes_are_painted_in_order_each_in_its_color() {
    let texels = painted(
        "<rect width='4' height='2' fill='#ff0000'/>
         <rect x='2' width='2' height='4' fill='#0000ff' opacity='0.5'/>",
    );
    assert_eq!(at(&texels, 0, 0), [255, 0, 0, 255]);
    assert_eq!(at(&texels, 7, 0), [127, 0, 128, 255]);
    assert_eq!(at(&texels, 7, 7), [0, 0, 128, 128], "premultiplied");
    assert_eq!(at(&texels, 0, 7), [0; 4]);
}

#[test]
fn an_open_path_with_a_gradient_over_its_box_covers_no_more_than_in_a_color() {
    let gradient = "<linearGradient id='g'><stop stop-color='#ff0000'/>
        <stop offset='1' stop-color='#ff0000'/></linearGradient>";
    for path in [
        "<path d='M0.5 0.5L3 2L1 3.5' fill='none' stroke-linecap='round' stroke='red'/>",
        "<path d='M0 0L4 1L1 4' fill='red'/>",
    ] {
        let in_color = painted(path);
        let with_gradient = path.replace("red", "url(#g)");
        assert_eq!(painted(&format!("{gradient}{with_gradient}")), in_color);
    }
}

const OVER: &str = "<rect width='3' height='4' fill='#ff0000'/>
    <rect x='1' width='3' height='4' fill='#0000ff'/>";

#[test]
fn a_group_fades_as_one_picture() {
    let texels = painted(&format!("<g opacity='.5'>{OVER}</g>"));
    assert_eq!(at(&texels, 0, 0), [128, 0, 0, 128]);
    assert_eq!(
        at(&texels, 4, 4),
        [0, 0, 128, 128],
        "nothing red shows through"
    );
    let line = painted(
        "<rect x='1' y='1' width='2' height='2' fill='#ff0000' stroke='#0000ff'
         opacity='0.5'/>",
    );
    assert_eq!(at(&line, 2, 2), [0, 0, 128, 128], "nor through a line");
}

#[test]
fn a_faded_group_in_another_fades_twice() {
    let texels = painted(&format!(
        "<rect width='4' height='4' fill='#00ff00'/>
         <g opacity='.5'>{OVER}<g opacity='.5'>
         <rect width='4' height='2' fill='#fff'/><rect width='4' height='1' fill='#fff'/>
         </g></g>"
    ));
    assert_eq!(at(&texels, 4, 7), [0, 127, 128, 255]);
    assert_eq!(at(&texels, 4, 0), [64, 191, 128, 255]);
}

#[test]
fn a_group_of_an_icon_covers_as_it_fades() {
    let svg = format!("<svg viewBox='0 0 4 4'><g opacity='.5'>{OVER}</g></svg>");
    let drawing = aratu_svg::parse(&svg).expect("a drawing");
    let mut rasterizer = Rasterizer::default();
    let mask = drawing.cover([10.0, -8.0], [8.0; 2], 64, &mut rasterizer);
    let mask = mask.expect("an icon");
    assert_eq!((mask.left, mask.top), (10, -8));
    assert_eq!((mask.width, mask.height), (8, 8));
    assert_eq!(mask.texels, [128; 64]);
    let mask = drawing.cover([0.0; 2], [80.0; 2], 64, &mut rasterizer);
    assert_eq!(mask, None, "longer than the longest side");
}

#[test]
fn a_drawing_covers_a_box_as_much_as_it_paints_there() {
    let shapes = "<rect x='-2' width='4' height='2' fill='#fff'/>
        <circle cx='3' cy='3' r='1.5' fill='#f00' opacity='.5'/>";
    let faded = format!("{shapes}<g opacity='.5'>{OVER}</g>");
    for inside in [shapes, &faded] {
        let svg = format!("<svg viewBox='0 0 4 4'>{inside}</svg>");
        let drawing = aratu_svg::parse(&svg).expect("a drawing");
        let mut rasterizer = Rasterizer::default();
        let whole = [[0.0; 2], [8.0; 2]];
        let covered = drawing.cover_box(whole, [8, 8], &mut rasterizer);
        let is_near = |(one, other): (&u8, &u8)| one.abs_diff(*other) <= 1;
        let painted = drawing.paint([8, 8]);
        let alphas: Vec<u8> = painted.chunks_exact(4).map(|texel| texel[3]).collect();
        assert!(covered.iter().zip(&alphas).all(is_near), "{covered:?}");
        let cut = drawing.cover_box([[-3.0, 0.0], [5.0, 8.0]], [4, 8], &mut rasterizer);
        let middle = covered.chunks_exact(8).flat_map(|row| &row[3..7]);
        assert!(cut.iter().zip(middle).all(is_near), "{cut:?}");
    }
}

#[test]
fn a_drawing_is_stretched_over_the_box_it_covers() {
    let svg = "<svg viewBox='2 0 4 4'><path d='M2 0h2v4H2z'/></svg>";
    let drawing = aratu_svg::parse(svg).expect("a drawing");
    let mut rasterizer = Rasterizer::default();
    let wide = drawing.cover_box([[0.0; 2], [8.0, 2.0]], [8, 2], &mut rasterizer);
    assert_eq!(wide, [[255, 255, 255, 255, 0, 0, 0, 0]; 2].concat());
    let away = drawing.cover_box([[9.0; 2], [12.0; 2]], [2, 2], &mut rasterizer);
    assert_eq!(away, [0; 4]);
}

const ALL: &str = "<rect width='4' height='4' fill='#ff0000'/>
    <rect width='4' height='4' fill='#0000ff'/>";

#[test]
fn a_box_cuts_a_group_at_any_part_of_a_pixel() {
    let texels = painted(&format!(
        "<clipPath id='a'><rect x='1.25' y='1' width='1.5' height='2'/></clipPath>
         <g clip-path='url(#a)'>{ALL}</g>"
    ));
    let row = [0, 1, 2, 3, 4, 5, 6].map(|x| at(&texels, x, 3)[3]);
    assert_eq!(
        row,
        [0, 0, 192, 255, 255, 192, 0],
        "two shapes at half a pixel"
    );
    assert_eq!(at(&texels, 3, 1), [0; 4]);
    assert_eq!(at(&texels, 3, 2), [0, 0, 255, 255]);
    let once = painted(&format!(
        "<clipPath id='a'><rect x='1.25' y='1' width='1.5' height='2'/></clipPath>
         <g clip-path='url(#a)' opacity='.5'>{ALL}</g>"
    ));
    assert_eq!(at(&once, 3, 3), [0, 0, 128, 128]);
}

#[test]
fn a_group_shows_where_all_its_stencils_cover() {
    let texels = painted(&format!(
        "<clipPath id='a'><path d='M0 0h4v4z'/></clipPath>
         <clipPath id='b' clip-path='url(#a)'><path d='M0 0h4L0 4z'/></clipPath>
         <g clip-path='url(#b)'>{ALL}</g>"
    ));
    let inside = [at(&texels, 4, 0), at(&texels, 3, 1)];
    assert_eq!(inside, [[0, 0, 255, 255]; 2]);
    let outside = [at(&texels, 0, 4), at(&texels, 7, 4), at(&texels, 4, 6)];
    assert_eq!(outside, [[0; 4]; 3]);
}

#[test]
fn an_edge_in_a_pixel_cuts_it_once() {
    let half = "<clipPath id='a'><path d='M1.25 0H4V4H1.25V2z'/></clipPath>";
    let texels = painted(&format!("{half}<g clip-path='url(#a)'>{ALL}</g>"));
    let row = [1, 2, 3].map(|x| at(&texels, x, 3)[3]);
    assert_eq!(row, [0, 128, 255], "by a stencil");
    let texels = painted(
        "<clipPath id='a'><rect x='1.25' width='3' height='4'/></clipPath>
         <clipPath id='b'><path d='M0 0H4V4H0V2z'/></clipPath>
         <g clip-path='url(#a)'><g clip-path='url(#b)'>
         <rect width='4' height='4'/></g></g>",
    );
    let row = [1, 2, 3].map(|x| at(&texels, x, 3)[3]);
    assert_eq!(row, [0, 128, 255], "by a box around a stencil");
}

#[test]
fn a_stencil_hides_what_is_beside_it() {
    for (curve, shown) in [("M1 0Q3 2 1 4z", 3), ("M3 0Q1 2 3 4z", 4)] {
        let texels = painted(&format!(
            "<clipPath id='a'><path d='{curve}'/></clipPath>
             <g clip-path='url(#a)'>{ALL}</g>"
        ));
        let row: Vec<_> = (0..8).filter(|x| at(&texels, *x, 4)[3] > 0).collect();
        assert!(row.contains(&shown) && row.len() == 2, "{curve}: {row:?}");
    }
}

const LIGHTS: &str = "<rect width='1' height='4' fill='#fff'/>
    <rect x='1' width='1' height='4' fill='#808080'/>
    <rect x='2' width='1' height='4' fill='#ff0000'/>
    <rect x='3' width='1' height='4' fill='#000'/>";

#[test]
fn a_mask_shows_a_group_where_it_is_light_or_where_it_covers() {
    let row = |kind: &str| {
        let texels = painted(&format!(
            "<mask id='a' mask-type='{kind}'>{LIGHTS}</mask><g mask='url(#a)'>{ALL}</g>"
        ));
        [0, 2, 4, 6].map(|x| at(&texels, x, 4)[3])
    };
    assert_eq!(row("luminance"), [255, 128, 54, 0]);
    assert_eq!(row("alpha"), [255; 4]);
}

#[test]
fn a_mask_may_fade_and_be_in_the_units_of_a_box() {
    let texels = painted(&format!(
        "<linearGradient id='fade'><stop stop-color='#fff'/>
         <stop offset='1' stop-color='#fff' stop-opacity='0'/></linearGradient>
         <mask id='a' maskContentUnits='objectBoundingBox'>
         <rect width='1' height='.5' fill='url(#fade)'/></mask>
         <g mask='url(#a)'>{ALL}</g>"
    ));
    let row = [0, 4, 7].map(|x| at(&texels, x, 2)[3]);
    assert_eq!(row, [239, 112, 16]);
    assert_eq!(at(&texels, 0, 5), [0; 4]);
}

#[test]
fn a_mask_of_what_covers_fades_with_its_gradient() {
    let texels = |end: &str| {
        painted(&format!(
            "<linearGradient id='g'><stop/><stop offset='1' {end}/></linearGradient>
             <mask id='a' style='mask-type:alpha'><rect width='4' height='4' fill='url(#g)'/></mask>
             <rect width='4' height='4' fill='#ff0000' mask='url(#a)'/>"
        ))
    };
    let faded = texels("stop-opacity='0'");
    let alphas = [0, 3, 7].map(|x| at(&faded, x, 0)[3]);
    assert!(
        alphas[0] > 220 && (110..150).contains(&alphas[1]) && alphas[2] < 35,
        "{alphas:?}"
    );
    let whole = texels("stop-color='#ffffff'");
    assert!(whole.iter().all(|texel| *texel == [255, 0, 0, 255]));
}

#[test]
fn a_mask_makes_a_hole_in_an_icon() {
    let svg = format!(
        "<svg viewBox='0 0 4 4'><mask id='a'><rect width='4' height='4' fill='#fff'/>
         <rect x='1' y='1' width='2' height='2'/></mask><g mask='url(#a)'>{ALL}</g></svg>"
    );
    let drawing = aratu_svg::parse(&svg).expect("a drawing");
    let mut rasterizer = Rasterizer::default();
    let mask = drawing.cover([0.0; 2], [4.0; 2], 64, &mut rasterizer);
    let mask = mask.expect("an icon");
    assert_eq!(mask.texels[..8], [255, 255, 255, 255, 255, 0, 0, 255]);
}

#[test]
fn what_is_cut_from_an_icon_is_not_covered() {
    let icon = |clip: &str| {
        let svg = format!(
            "<svg viewBox='0 0 4 4'><clipPath id='a'>{clip}</clipPath>
             <g clip-path='url(#a)'>{ALL}</g></svg>"
        );
        let drawing = aratu_svg::parse(&svg).expect("a drawing");
        let mut rasterizer = Rasterizer::default();
        let mask = drawing.cover([0.0; 2], [8.0; 2], 64, &mut rasterizer);
        let mask = mask.expect("an icon");
        let size = [mask.width, mask.height];
        ([mask.left, mask.top], size, mask.texels.to_vec())
    };
    let (corner, size, texels) = icon("<rect x='1' y='1' width='2' height='1'/>");
    assert_eq!((corner, size), ([2, 2], [4, 2]));
    assert_eq!(texels, [255; 8]);
    let (corner, size, texels) = icon("<path d='M1 1h1v1H1zM3 1h1v2H3z'/>");
    assert_eq!((corner, size), ([2, 2], [6, 4]));
    assert_eq!(texels[..6], [255, 255, 0, 0, 255, 255]);
    assert_eq!(texels[18..], [0, 0, 0, 0, 255, 255]);
}

#[test]
fn groups_past_the_memory_for_layers_do_not_fade() {
    let deep = "<g opacity='.5'><rect width='4' height='4' fill='#ff0000'/>".repeat(40);
    let deep = deep + "<rect width='4' height='4' fill='#00ff00'/>";
    let green = |side: u32| painted_as_large_as(side, &deep)[0][1];
    assert_eq!(green(600), 16, "half of a half, four times, and no more");
    assert!(green(8) < 2, "a small one has room for all of them");
    let beside = "<g opacity='.5'><rect width='4' height='4' fill='#ff0000'/>
        <rect width='4' height='4' fill='#00ff00'/></g>";
    let texels = painted(&beside.repeat(7));
    assert_eq!(at(&texels, 4, 4), [0, 254, 0, 254], "one after another");
}

#[test]
fn what_is_past_the_box_is_cut() {
    let texels = painted("<circle cx='4' cy='4' r='90' fill='lime'/>");
    assert!(texels.iter().all(|texel| *texel == [0, 255, 0, 255]));
}

#[test]
fn nothing_shows_beside_the_view_box() {
    let wide = "<svg viewBox='0 0 4 2'><rect y='-9' width='4' height='20'/></svg>";
    let texels = aratu_svg::parse(wide).expect("a drawing").paint([8, 8]);
    let rows = texels.chunks_exact(8 * 4);
    let rows: Vec<_> = rows.map(|row| row[3]).collect();
    assert_eq!(rows, [0, 0, 255, 255, 255, 255, 0, 0]);
}

#[test]
fn a_gradient_goes_along_the_box_of_a_shape_or_the_drawing() {
    const STOPS: &str = "<stop stop-color='#f00'/><stop offset='100%' stop-color='#00f'/>";
    let of_box = painted(&format!(
        "<linearGradient id='a'>{STOPS}</linearGradient>
         <rect x='2' width='2' height='4' fill='url(#a)'/>"
    ));
    assert_eq!(at(&of_box, 0, 0), [0; 4]);
    let [first, last] = [4, 7].map(|x| at(&of_box, x, 3));
    assert!(first[0] > 200 && first[2] < 55, "{first:?}");
    assert!(last[0] < 55 && last[2] > 200, "{last:?}");

    let of_drawing = painted(&format!(
        "<g fill='url(#b)'><rect x='2' width='2' height='4'/></g>
         <defs><linearGradient id='b' gradientUnits='userSpaceOnUse' x2='4'>{STOPS}
         </linearGradient></defs>"
    ));
    let first = at(&of_drawing, 4, 3);
    assert!(first[0].abs_diff(112) < 4, "past the middle: {first:?}");
}

#[test]
fn a_gradient_takes_its_stops_from_another() {
    let texels = painted(
        "<defs><linearGradient id='colors'><stop offset='0' stop-color='white'/>
         <stop offset='1' style='stop-color:#000;stop-opacity:0'/></linearGradient>
         <radialGradient id='a' cx='50%' cy='50%' r='.5' xlink:href='#colors'/></defs>
         <rect width='4' height='4' fill='url(#a)'/>",
    );
    let middle = at(&texels, 4, 4);
    assert!(middle[0] > 200 && middle[3] > 200, "{middle:?}");
    assert_eq!(at(&texels, 0, 0), [0; 4], "past its circle");
}
