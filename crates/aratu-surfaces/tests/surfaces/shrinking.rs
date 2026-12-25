//! A page that the app scales, moves and cuts along round corners in each frame, as it does while a
//! finger goes back.

use aratu_scene::{Clip, Placement, Radii, Rect, Transform};

use crate::pages::{Stack, list_clip, whole};
use crate::window::{HEIGHT, WIDTH};

const STEPS: u32 = 30;
const RADIUS: f32 = 18.0;

#[derive(Clone, Copy)]
struct Look {
    scale: f32,
    offset: [f32; 2],
    radius: f32,
}

const AT_REST: Look = Look {
    scale: 1.0,
    offset: [0.0, 0.0],
    radius: 0.0,
};

fn shrunk(part: f32) -> Look {
    Look {
        scale: 1.0 - 0.12 * part,
        offset: [18.0, 25.0].map(|by: f32| (by * part).round()),
        radius: RADIUS * part,
    }
}

impl Stack {
    fn look_as(&mut self, look: Look) {
        let [x, y] = look.offset;
        let center = [WIDTH as f32 / 2.0 + x, HEIGHT as f32 / 2.0 + y];
        let transform = Transform::around(center, look.scale, 0.0);
        let shown = |rect: Rect| transform.bounds(rect.at(rect.x + x, rect.y + y));
        let page = Clip::rounded(shown(whole()), Radii::all(look.radius * look.scale));
        let list = Clip::from(shown(list_clip(0.0))).within(&page);
        let clips = [Some(page).filter(|_| look.radius > 0.0), Some(list)];
        for (layer, clip) in self.above.into_iter().zip(clips) {
            self.window.scene[layer].place(Placement {
                offset: look.offset,
                transform,
                clip,
                ..Placement::default()
            });
        }
    }
}

fn windows_drawn(look: impl Fn(f32) -> Look) -> f32 {
    let mut stack = Stack::new();
    stack.window.tree.compositor_mut().can_scale = true;
    stack.look_as(AT_REST);
    stack.window.frame();
    stack.look_as(look(0.0));
    stack.window.frame();
    let mut pixels = 0;
    for step in 1..=STEPS {
        stack.look_as(look(step as f32 / STEPS as f32));
        pixels += stack.window.frame().0.pixels;
    }
    pixels as f32 / (WIDTH * HEIGHT) as f32
}

#[test]
fn a_page_is_drawn_again_as_much_as_its_look_changes() {
    let only_moved = |part| Look {
        offset: shrunk(part).offset,
        ..AT_REST
    };
    let only_rounded = |part| Look {
        radius: shrunk(part).radius,
        ..AT_REST
    };
    let with_the_same_corners = |part| Look {
        radius: RADIUS,
        ..shrunk(part)
    };
    let with_no_corners = |part| Look {
        radius: 0.0,
        ..shrunk(part)
    };
    assert_eq!(windows_drawn(only_moved), 0.0);
    for (name, drawn, most) in [
        ("rounded", windows_drawn(only_rounded), 2.6),
        (
            "with the same corners",
            windows_drawn(with_the_same_corners),
            3.0,
        ),
        ("whole", windows_drawn(shrunk), 20.0),
        ("with no corners", windows_drawn(with_no_corners), 27.0),
    ] {
        assert!(drawn <= most, "{name}: {drawn} windows in {STEPS} frames");
    }
}
