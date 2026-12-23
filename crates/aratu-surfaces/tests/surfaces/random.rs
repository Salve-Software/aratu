//! A screen of an app that is used at random: a list whose rows are used again, a strip to scroll
//! to the side, a thumb that follows, and things that fade and slide over them.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba};

use crate::window::{HEIGHT, WIDTH, Window, row};

const ROWS_MADE: u32 = 14;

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

struct App {
    window: Window,
    list: LayerId,
    rows: Vec<QuadId>,
    scrolled: f32,
    strip: LayerId,
    aside: f32,
    thumb: LayerId,
    cover: LayerId,
    dot: LayerId,
}

impl App {
    fn new() -> Self {
        let mut window = Window::new();
        window.add_page();
        let (list, rows) = window.add_list(ROWS_MADE);
        let strip = window.scene.push_layer();
        for at in 0..12 {
            let card = Rect::new(8.0 + 90.0 * at as f32, 20.0, 80.0, 70.0);
            let style = QuadStyle::fill(Rgba::rgb(30, 20 * at, 200)).radius(12.0);
            window.scene[strip].quads.insert(card, style);
        }
        let across = Rect::new(0.0, 10.0, WIDTH as f32, 100.0);
        window.scene[strip].set_clip(Some(across));
        let [thumb, cover, dot] = [(); 3].map(|()| window.scene.push_layer());
        let bar = Rect::new(312.0, 130.0, 4.0, 60.0);
        let gray = QuadStyle::fill(Rgba::new(90, 90, 90, 160)).radius(2.0);
        window.scene[thumb].quads.insert(bar, gray);
        let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        let paper = QuadStyle::fill(Rgba::rgb(250, 250, 240));
        window.scene[cover].quads.insert(whole, paper);
        let title = Rect::new(20.0, 200.0, 200.0, 30.0);
        (window.scene[cover].quads).insert(title, QuadStyle::fill(Rgba::BLACK).radius(4.0));
        window.scene[cover].set_opacity(0.0);
        let round = QuadStyle::fill(Rgba::rgb(220, 40, 40)).radius(9.0);
        (window.scene[dot].quads).insert(Rect::new(100.0, 90.0, 18.0, 18.0), round);
        Self {
            window,
            list,
            rows,
            scrolled: 0.0,
            strip,
            aside: 0.0,
            thumb,
            cover,
            dot,
        }
    }

    fn scroll(&mut self, by: f32) {
        self.scrolled = (self.scrolled + by).clamp(0.0, 30_000.0);
        let scene = &mut self.window.scene;
        scene[self.list].set_offset([0.0, -self.scrolled]);
        scene[self.thumb].set_offset([0.0, (self.scrolled / 100.0).round()]);
        let first = (self.scrolled / 40.0) as u32;
        for at in first..first + ROWS_MADE {
            let slot = self.rows[(at % ROWS_MADE) as usize];
            scene[self.list].quads.set_rect(slot, row(at));
        }
    }

    fn act(&mut self, random: &mut Random) {
        let scene = &mut self.window.scene;
        match random.below(12) {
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
                let style = QuadStyle::fill(random.color()).radius(6.0);
                scene[self.list].quads.set_style(row, style);
            }
            7 => scene[self.cover].set_opacity(random.below(5) as f32 / 4.0),
            8 => scene[self.cover].set_offset([random.below(4) as f32 * 80.0, 0.0]),
            9 => scene[self.dot].set_offset([random.below(90) as f32, 0.0]),
            10 => while let (0..2, Ok(true)) = (random.below(4), self.window.tree.prepare()) {},
            _ => {
                self.window.frame();
                let Ok(()) = self.window.tree.rest();
                self.window.expect_the_scene();
            }
        }
    }
}

#[test]
fn an_app_used_at_random_looks_as_if_drawn_whole() {
    for seed in 1..=4 {
        let mut random = Random(seed);
        let mut app = App::new();
        app.window.tree.compositor_mut().frames_held = seed as usize % 3;
        app.window.frame();
        for _ in 0..80 {
            for _ in 0..=random.below(3) {
                app.act(&mut random);
            }
            app.window.frame();
        }
    }
}
