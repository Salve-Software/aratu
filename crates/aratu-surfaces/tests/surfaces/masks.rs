//! Lists that are seen through a mask with soft ends, which the compositor goes on moving.

use aratu_scene::{
    LayerId, MaskPart, Masking, Placement, QuadId, QuadStyle, Rect, Rgba, ScrollView, Track,
};

use crate::window::{HEADER, HEIGHT, REFRESH, SOFT_END, TILE_PIXELS, WIDTH, Window, add_soft_ends};

const SOFT_PIXELS: u64 = 2 * WIDTH as u64 * SOFT_END as u64;

struct Masked {
    window: Window,
    page: LayerId,
    title: QuadId,
    list: LayerId,
    shape: LayerId,
}

fn mask(window: &mut Window, shape: LayerId, content: LayerId) {
    for (layer, is_shape) in [(shape, true), (content, false)] {
        let within = Some(MaskPart {
            base: shape,
            is_shape,
        });
        let around = None;
        (window.scene).set_masking(layer, Masking { within, around });
    }
}

fn list_under_a_mask() -> Masked {
    list_under_a_mask_over(|_| ())
}

fn list_under_a_mask_over(add_what_is_behind: impl FnOnce(&mut Window)) -> Masked {
    let mut window = Window::new();
    let page = window.add_page();
    let ink = QuadStyle::fill(Rgba::BLACK).radius(4.0);
    let title = Rect::new(20.0, HEADER - 40.0, 200.0, 60.0);
    let title = window.scene[page].quads.insert(title, ink);
    add_what_is_behind(&mut window);
    let (list, _) = window.add_list(100);
    let clip = window.scene[list].placement().clip.expect("a list is cut");
    let shape = add_soft_ends(&mut window.scene, (list, clip));
    mask(&mut window, shape, list);
    let is_sideways = false;
    let view = ScrollView {
        base: list,
        is_sideways,
    };
    window.scene.set_scroll_view(list, Some(view));
    Masked {
        window,
        page,
        title,
        list,
        shape,
    }
}

#[test]
fn a_list_that_scrolls_under_soft_ends_draws_only_the_tiles_that_come() {
    let Masked {
        mut window, list, ..
    } = list_under_a_mask();
    let (work, _) = window.frame();
    let (of_list, of_title) = (3 * TILE_PIXELS, 2 * TILE_PIXELS);
    assert!(work.pixels <= of_list + of_title + SOFT_PIXELS);
    let mut drawn = Vec::new();
    for step in 1..=64 {
        window.scene[list].set_offset([0.0, -4.0 * step as f32]);
        let (work, told) = window.frame();
        assert_eq!(told.placed, 1, "only the list moves");
        drawn.extend((work.pixels > 0).then_some(work.pixels));
    }
    assert!(drawn.len() <= 2, "256 pixels are two tiles: {drawn:?}");
}

#[test]
fn what_is_behind_soft_ends_is_drawn_again_only_where_it_changes() {
    let Masked {
        mut window,
        page,
        title,
        ..
    } = list_under_a_mask();
    window.frame();
    let drawn = [50, 100, 150, 200].map(|red| {
        let red = QuadStyle::fill(Rgba::rgb(red, 0, 0)).radius(4.0);
        window.scene[page].quads.set_style(title, red);
        window.frame().0.pixels
    });
    let (own, behind) = (204 * 64, WIDTH as u64 * 24);
    let last = drawn[3];
    assert!((1..=own + behind).contains(&last), "{drawn:?}");
}

#[test]
fn a_page_takes_a_list_and_its_soft_ends_along() {
    let Masked {
        mut window,
        page,
        list,
        shape,
        ..
    } = list_under_a_mask();
    window.frame();
    let mut drawn = Vec::new();
    for step in 0..12 {
        let x = 20.0 * step as f32;
        let whole = Rect::new(x, HEADER, WIDTH as f32, HEIGHT as f32 - HEADER);
        for layer in [page, list, shape] {
            let clip = (layer != page).then(|| whole.into());
            let offset = [x, 0.0];
            window.scene[layer].place(Placement {
                offset,
                clip,
                ..Placement::default()
            });
        }
        drawn.push(window.frame().0.pixels);
    }
    assert_eq!(drawn[3..], [0; 9], "it moves as a whole: {drawn:?}");
}

#[test]
fn a_list_that_fades_with_its_mask_is_drawn_once() {
    let Masked {
        mut window, shape, ..
    } = list_under_a_mask();
    window.frame();
    let own = window.scene[shape].placement();
    let fades = (0..=12).map(|step| Placement {
        opacity: 1.0 - step as f32 / 16.0,
        ..own
    });
    let fades: Vec<_> = fades.collect();
    let track = Track::new(window.now + REFRESH, REFRESH, fades);
    window.scene.play_track(shape, track);
    let drawn: Vec<_> = (0..12).map(|_| window.frame().0.pixels).collect();
    let times = drawn.iter().filter(|pixels| **pixels > 0).count();
    assert!(times <= 2, "it is one group on the way: {drawn:?}");
    window.tree.rest().unwrap();
    window.expect_the_scene();
}

#[test]
fn what_another_mask_hides_does_not_show_through_soft_ends() {
    for height in [0.0, 20.0, HEIGHT as f32] {
        let Masked { mut window, .. } = list_under_a_mask_over(|window| {
            let [shape, content] = [window.scene.push_layer(), window.scene.push_layer()];
            let above = Rect::new(0.0, 0.0, WIDTH as f32, height);
            let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
            let ink = QuadStyle::fill(Rgba::BLACK).radius(9.0);
            window.scene[shape].quads.insert(above, ink);
            let red = QuadStyle::fill(Rgba::rgb(200, 0, 0));
            window.scene[content].quads.insert(whole, red);
            window.scene[shape].set_clip(Some(whole.into()));
            mask(window, shape, content);
        });
        window.frame();
    }
}

#[test]
fn a_color_behind_all_shows_through_soft_ends() {
    let Masked {
        mut window, page, ..
    } = list_under_a_mask();
    window.scene.remove_layer(page);
    window.frame();
    let buffers = window.tree.compositor().shown_buffers();
    assert_eq!(buffers, 3 + 2, "of the list, and one for each end");
}
