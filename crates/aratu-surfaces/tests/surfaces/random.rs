//! A screen of an app that is used at random: a list whose rows are used again and that has a card
//! with round corners, badges in layers of their own on its rows, a round strip to scroll to the
//! side, a thumb that follows, and things that fade and slide over them. At times the list is seen
//! through a mask that fades its ends, and so is its card through one that goes along. In some of them
//! the list goes sideways too.

use aratu_scene::{
    Clip, Gradient, LayerId, MaskPart, Masking, Placement, QuadId, QuadStyle, Radii, Rect, Rgba,
    Scene, ScrollView, Track, Transform,
};

use crate::window::{HEADER, HEIGHT, REFRESH, WIDTH, Window, add_soft_ends, row};

const ROWS_MADE: u32 = 14;
const SIZES: [[f32; 2]; 5] = [[0.4; 2], [1.0; 2], [1.0; 2], [1.6; 2], [1.6, 0.4]];
const STEPS_BY_HAND: [f32; 7] = [0.97, 0.98, 0.99, 1.01, 1.02, 0.7, 1.4];
const WHOLE_IN_EVERY_SIZE: f32 = 5.0;
const CARD: Rect = Rect::new(20.0, HEADER, 280.0, 110.0);
const BETWEEN_CARDS: f32 = 560.0;

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn color(&mut self) -> Rgba {
        let [r, g, b] = [0; 3].map(|_| self.below(256) as u8);
        Rgba::new(r, g, b, if self.below(3) == 0 { 120 } else { 255 })
    }
}

struct Badge {
    layer: LayerId,
    quad: QuadId,
    aside: f32,
}

struct App {
    window: Window,
    list: LayerId,
    badges: Vec<Badge>,
    card: LayerId,
    ends: LayerId,
    disc: LayerId,
    rows: Vec<QuadId>,
    goes_both_ways: bool,
    across: f32,
    scrolled: f32,
    strip: LayerId,
    aside: f32,
    thumb: LayerId,
    cover: [LayerId; 2],
    size_of_cover: [f32; 2],
    dot: LayerId,
    panel: (LayerId, [QuadId; 3]),
}

impl Badge {
    fn new(scene: &mut Scene, at: u32) -> Self {
        let color = Rgba::new(
            15 * at as u8,
            200,
            90,
            if at.is_multiple_of(3) { 130 } else { 255 },
        );
        let layer = scene.push_layer();
        let look = QuadStyle::fill(color).radius(8.0);
        Self {
            layer,
            quad: scene[layer].quads.insert(Rect::default(), look),
            aside: 0.0,
        }
    }

    fn follow(&self, scene: &mut Scene, (list, at): (LayerId, u32)) {
        let layer = &mut scene[self.layer];
        let Rect { x, y, .. } = row(at);
        let spot = Rect::new(x + 200.0, y + 6.0, 60.0, 26.0);
        layer.quads.set_rect(self.quad, spot);
        let opacity = layer.placement().opacity;
        let of_list = scene[list].placement();
        let offset = [self.aside + of_list.offset[0], of_list.offset[1]];
        scene[self.layer].place(Placement {
            offset,
            opacity,
            ..of_list
        });
    }
}

impl App {
    fn new(radius_of_list: f32, goes_both_ways: bool) -> Self {
        let mut window = Window::new();
        window.add_page();
        let (list, rows) = window.add_list(ROWS_MADE);
        let place = window.scene[list].placement();
        let below = place.clip_rect().expect("a list is cut");
        let clip = Clip::rounded(below, Radii::all(radius_of_list));
        window.scene[list].set_clip(Some(clip));
        let badges = (0..ROWS_MADE).map(|at| Badge::new(&mut window.scene, at));
        let badges = badges.collect();
        let ends = add_soft_ends(&mut window.scene, (list, clip));
        let disc = window.scene.push_layer();
        let faint = Rgba::new(0, 0, 0, 90);
        let round = Gradient::new([(0.0, faint), (0.4, Rgba::BLACK), (1.0, faint)]);
        let round = window.scene.gradient_style(&round.angle(1.0)).radius(55.0);
        (window.scene[disc].quads).insert(Rect::new(60.0, HEADER, 200.0, 110.0), round);
        let [card, strip] = [(); 2].map(|()| window.scene.push_layer());
        let wide = Rect::new(0.0, HEADER - 10.0, 320.0, 140.0);
        let spot = Rect::new(250.0, HEADER - 30.0, 80.0, 80.0);
        let paper = QuadStyle::fill(Rgba::rgb(200, 210, 60));
        let stain = QuadStyle::fill(Rgba::new(120, 30, 200, 150)).radius(40.0);
        for (rect, style) in [(wide, paper), (spot, stain)] {
            window.scene[card].quads.insert(rect, style);
        }
        for at in 0..12 {
            let card = Rect::new(8.0 + 90.0 * at as f32, 20.0, 80.0, 70.0);
            let style = QuadStyle::fill(Rgba::rgb(30, 20 * at, 200)).radius(12.0);
            window.scene[strip].quads.insert(card, style);
        }
        let across = Rect::new(0.0, 10.0, WIDTH as f32, 100.0);
        let round = Clip::rounded(across, Radii::all(14.0));
        window.scene[strip].set_clip(Some(round));
        let [thumb, cover, on_cover, dot] = [(); 4].map(|()| window.scene.push_layer());
        let bar = Rect::new(312.0, 130.0, 4.0, 60.0);
        let gray = QuadStyle::fill(Rgba::new(90, 90, 90, 160)).radius(2.0);
        window.scene[thumb].quads.insert(bar, gray);
        let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        let paper = QuadStyle::fill(Rgba::rgb(250, 250, 240));
        window.scene[cover].quads.insert(whole, paper);
        let title = Rect::new(20.0, 200.0, 200.0, 30.0);
        (window.scene[cover].quads).insert(title, QuadStyle::fill(Rgba::BLACK).radius(4.0));
        let badge = QuadStyle::fill(Rgba::rgb(0, 120, 90)).radius(11.0);
        (window.scene[on_cover].quads).insert(Rect::new(250.0, 400.0, 50.0, 50.0), badge);
        for layer in [cover, on_cover] {
            window.scene[layer].set_opacity(0.0);
        }
        let round = QuadStyle::fill(Rgba::rgb(220, 40, 40)).radius(9.0);
        (window.scene[dot].quads).insert(Rect::new(100.0, 90.0, 18.0, 18.0), round);
        let panel = window.scene.push_layer();
        let shade = QuadStyle::shadow(Rgba::new(0, 0, 0, 70), 8.0).radius(10.0);
        let edged = QuadStyle::fill(Rgba::new(240, 240, 255, 235)).radius(10.0);
        let dent = QuadStyle::inner_shadow(Rgba::BLACK, 7.0, [-3.0, 5.0], 1.0).radius(10.0);
        let looks = [shade, edged.border(2.0, Rgba::rgb(60, 60, 200)), dent];
        let side = Rect::new(40.0, 300.0, 120.0, 90.0);
        let parts = looks.map(|look| window.scene[panel].quads.insert(side, look));
        let mut app = Self {
            window,
            list,
            badges,
            card,
            ends,
            disc,
            rows,
            goes_both_ways,
            across: 0.0,
            scrolled: 0.0,
            strip,
            aside: 0.0,
            thumb,
            cover: [cover, on_cover],
            size_of_cover: [1.0, 1.0],
            dot,
            panel: (panel, parts),
        };
        app.mask([false; 2]);
        app.scroll(0.0);
        app
    }

    fn mask(&mut self, [has_fading_ends, has_disc]: [bool; 2]) {
        let content = |base: LayerId, is_there: bool| {
            let is_shape = false;
            is_there.then_some(MaskPart { base, is_shape })
        };
        let in_ends = content(self.ends, has_fading_ends);
        let in_disc = content(self.disc, has_disc);
        let as_shape = |part: MaskPart| MaskPart {
            is_shape: true,
            ..part
        };
        let of_list = self.badges.iter().map(|badge| badge.layer);
        let inside = of_list.chain([self.list]).map(|layer| (layer, in_ends));
        let masked = inside.chain([
            (self.ends, in_ends.map(as_shape)),
            (self.card, in_disc.or(in_ends)),
        ]);
        for (layer, within) in masked {
            let around = None;
            (self.window.scene).set_masking(layer, Masking { within, around });
        }
        let within = in_disc.map(as_shape).or(in_ends);
        let around = in_ends.filter(|_| has_disc);
        (self.window.scene).set_masking(self.disc, Masking { within, around });
        for (layer, is_there) in [(self.ends, has_fading_ends), (self.disc, has_disc)] {
            self.window.scene[layer].set_opacity(if is_there { 1.0 } else { 0.0 });
        }
    }

    fn tell_scroll_views(&mut self) {
        let of_list = self.badges.iter().map(|badge| badge.layer);
        let of_list = of_list.chain([self.list, self.disc, self.card]);
        for layer in of_list.chain([self.strip]) {
            let (base, scrolls) = if layer == self.strip {
                (layer, [true, false])
            } else {
                (self.list, [self.goes_both_ways, true])
            };
            let view = ScrollView { base, scrolls };
            self.window.scene.set_scroll_view(layer, Some(view));
        }
    }

    fn scroll(&mut self, by: f32) {
        self.scrolled = (self.scrolled + by).clamp(0.0, 30_000.0);
        if self.goes_both_ways {
            self.across = (self.across + (by * 0.7).round()).clamp(0.0, 170.0);
        }
        let scene = &mut self.window.scene;
        scene[self.list].set_offset([-self.across, -self.scrolled]);
        scene[self.thumb].set_offset([0.0, (self.scrolled / 100.0).round()]);
        let first = (self.scrolled / 40.0) as u32;
        for at in first..first + ROWS_MADE {
            let slot = (at % ROWS_MADE) as usize;
            scene[self.list].quads.set_rect(self.rows[slot], row(at));
            self.badges[slot].follow(scene, (self.list, at));
        }
        let nearest = (self.scrolled / BETWEEN_CARDS).round() * BETWEEN_CARDS;
        let down = nearest + 210.0 - self.scrolled;
        let around = scene[self.list].placement().clip.expect("a list is cut");
        let place = CARD.at(CARD.x - self.across, CARD.y + down);
        let own = Clip::rounded(place, Radii::all(16.0));
        for layer in [self.disc, self.card] {
            let opacity = scene[layer].placement().opacity;
            scene[layer].place(Placement {
                offset: [-self.across, down],
                clip: Some(own.within(&around)),
                opacity,
                ..Placement::default()
            });
        }
    }

    fn move_cover_by_whole_pixels(&mut self, random: &mut Random) {
        let from = self.window.scene[self.cover[0]].placement();
        let to = Placement {
            offset: [random.below(5) as f32 * 80.0 / self.size_of_cover[0], 0.0],
            opacity: random.below(5) as f32 / 4.0,
            ..from
        };
        let steps = [1, 4, 8][random.below(3) as usize];
        let goes_at_once = to.opacity == 0.0 && random.below(3) > 0;
        let way = (0..=steps).map(|step| {
            let part = step as f32 / steps as f32;
            let faded = if goes_at_once { part.floor() } else { part };
            Placement {
                offset: [from.offset[0] + (to.offset[0] - from.offset[0]) * part, 0.0],
                opacity: from.opacity + (to.opacity - from.opacity) * faded,
                ..from
            }
        });
        let cuts: Vec<u32> = goes_at_once.then_some(steps - 1).into_iter().collect();
        let track = Track::new(self.window.now + REFRESH, REFRESH, way.collect::<Vec<_>>());
        let track = track.cut_after(cuts);
        for layer in self.cover {
            if steps == 1 {
                self.window.scene[layer].place(to);
            } else {
                self.window.scene.play_track(layer, track.clone());
            }
        }
    }

    // As two fingers do, a few frames in a row.
    fn scale_cover_by_hand(&mut self, random: &mut Random) {
        let by = STEPS_BY_HAND[random.below(7) as usize];
        let by = [[by, by], [by, by], [by, 1.0], [by, 1.0 / by]][random.below(4) as usize];
        for _ in 0..=random.below(5) {
            let is_back = random.below(9) == 0;
            self.size_of_cover = if is_back {
                [1.0, 1.0]
            } else {
                [0, 1].map(|axis| (self.size_of_cover[axis] * by[axis]).clamp(0.4, 2.6))
            };
            for layer in self.cover {
                let place = self.window.scene[layer].placement();
                self.window.scene[layer].place(Placement {
                    offset: [0.0, 0.0],
                    transform: Transform::around_axes([160.0, 200.0], self.size_of_cover, 0.0),
                    opacity: place.opacity.max(0.5),
                    ..place
                });
            }
            self.window.frame();
        }
    }

    fn grow_dot(&mut self, random: &mut Random) {
        let from = self.window.scene[self.dot].placement();
        let to = SIZES[random.below(5) as usize];
        let center = [from.offset[0] + 109.0, 99.0];
        let places = [from.transform.scale_axes(), to].map(|scale| Placement {
            transform: Transform::around_axes(center, scale, 0.0),
            opacity: random.below(4) as f32 / 3.0,
            ..from
        });
        let step = REFRESH * (1 + random.below(12));
        let track = Track::new(self.window.now + REFRESH, step, places);
        self.window.scene.play_track(self.dot, track);
    }

    fn resize_panel(&mut self, random: &mut Random) {
        let (layer, parts) = self.panel;
        let quads = &mut self.window.scene[layer].quads;
        let Rect { x, y, w, h } = quads.rect(parts[0]).expect("the panel");
        let (right, bottom) = (x + w, y + h);
        let mut to = |edge: f32, from: f32, until: f32| {
            let by = random.below(4) as f32 * (random.below(41) as f32 - 20.0);
            (edge + by).clamp(from, until)
        };
        let (x, y) = (to(x, 0.0, 150.0), to(y, 200.0, 330.0));
        let (right, bottom) = (to(right, x, 320.0), to(bottom, y, HEIGHT as f32));
        for part in parts {
            quads.set_rect(part, Rect::new(x, y, right - x, bottom - y));
        }
    }

    fn draw_ahead(&mut self, random: &mut Random) {
        let tree = &mut self.window.tree;
        tree.compositor_mut().is_slow = random.below(2) == 0;
        tree.compositor_mut().fails_next = random.below(6) == 0;
        while random.below(4) < 2 {
            let is_going_on = if random.below(3) == 0 {
                tree.stock_up()
            } else {
                tree.prepare()
            };
            if !is_going_on.unwrap_or(true) {
                break;
            }
        }
        tree.compositor_mut().fails_next = false;
    }

    fn act(&mut self, random: &mut Random) {
        let scene = &mut self.window.scene;
        match random.below(22) {
            20 | 21 => self.scale_cover_by_hand(random),
            18 | 19 => self.mask([(); 2].map(|()| random.below(2) == 0)),
            0..5 => {
                let by = random.below(220) as f32 - 70.0;
                self.scroll(by);
            }
            5 => {
                self.aside = (self.aside - random.below(80) as f32).max(-760.0);
                scene[self.strip].set_offset([self.aside, 0.0]);
            }
            6 => {
                let row = self.rows[random.below(ROWS_MADE) as usize];
                let colors = [(); 3].map(|()| random.color());
                let style = if random.below(2) == 0 {
                    scene.gradient_style(&Gradient::new(colors).angle(1.2))
                } else {
                    QuadStyle::fill(colors[0])
                };
                scene[self.list].quads.set_style(row, style.radius(6.0));
            }
            7 | 8 => self.move_cover_by_whole_pixels(random),
            9 => {
                let offset = [WHOLE_IN_EVERY_SIZE * random.below(18) as f32, 0.0];
                let place = scene[self.dot].placement();
                scene[self.dot].place(Placement { offset, ..place });
            }
            10 => self.draw_ahead(random),
            11 => drop(self.window.draw_without_showing()),
            12 => self.grow_dot(random),
            13 | 14 => self.resize_panel(random),
            15 | 16 => {
                let badge = &mut self.badges[random.below(ROWS_MADE) as usize];
                badge.aside = [0.0, 0.0, 0.0, -30.0][random.below(4) as usize];
                let opacity = [1.0, 1.0, 0.5, 0.0][random.below(4) as usize];
                scene[badge.layer].set_opacity(opacity);
                self.scroll(0.0);
            }
            _ => {
                self.window.frame();
                self.window.rest_as_the_shell_does();
            }
        }
    }
}

#[test]
fn an_app_used_at_random_looks_as_if_drawn_whole() {
    for seed in (1..=7).chain([271]) {
        let mut random = Random(seed);
        let radius_of_list = [0.0, 18.0][seed as usize / 2 % 2];
        let mut app = App::new(radius_of_list, seed.is_multiple_of(3));
        if seed % 4 != 1 {
            app.tell_scroll_views();
        }
        let compositor = app.window.tree.compositor_mut();
        compositor.frames_held = seed as usize % 3;
        compositor.can_scale = seed % 2 == 0;
        app.window.frame();
        for _ in 0..80 {
            for _ in 0..=random.below(3) {
                app.act(&mut random);
            }
            app.window.frame();
        }
    }
}
