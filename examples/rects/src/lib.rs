//! First spike: a board of rounded rectangles to drag and scroll.

use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::{App, Cx, Input, Pointer, Tick, View};

pub const BACKGROUND: Rgba = Rgba::hex(0x0f172a);

const CELL: f32 = 24.0;
const GAP: f32 = 4.0;
const RADIUS: f32 = 5.0;
const LONG_PRESS: Duration = Duration::from_millis(250);
const TOUCH_SLOP: f32 = 8.0;
const LIFTED_BORDER: QuadStyle = QuadStyle::fill(Rgba::WHITE).border(2.0, Rgba::hex(0xf97316));

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub count: usize,
    pub auto: bool,
    pub churn: usize,
    pub burst: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            count: 100_000,
            auto: false,
            churn: 0,
            burst: None,
        }
    }
}

pub struct Board {
    base: LayerId,
    overlay: LayerId,
    columns: usize,
    quads: Vec<QuadId>,
}

impl Board {
    pub fn new(scene: &mut Scene, count: usize) -> Self {
        let base = scene.push_layer();
        let overlay = scene.push_layer();
        let columns = (count as f64).sqrt().ceil().max(1.0) as usize;
        let quads = (0..count)
            .map(|index| {
                scene[base]
                    .quads
                    .insert(home(index, columns), style(index, columns))
            })
            .collect();
        Self {
            base,
            overlay,
            columns,
            quads,
        }
    }
}

fn home(index: usize, columns: usize) -> Rect {
    let (column, row) = (index % columns, index / columns);
    Rect::new(
        column as f32 * CELL + GAP / 2.0,
        row as f32 * CELL + GAP / 2.0,
        CELL - GAP,
        CELL - GAP,
    )
}

fn style(index: usize, columns: usize) -> QuadStyle {
    let (column, row) = (index % columns, index / columns);
    let fill = hue((column as f32 * 2.3 + row as f32 * 4.1) % 360.0);
    let style = QuadStyle::fill(fill).radius(RADIUS);
    if (column + row) % 7 == 0 {
        style.border(1.5, Rgba::new(255, 255, 255, 200))
    } else {
        style
    }
}

fn hue(degrees: f32) -> Rgba {
    const SATURATION: f32 = 0.70;
    const LIGHTNESS: f32 = 0.58;
    let chroma = (1.0 - (2.0 * LIGHTNESS - 1.0).abs()) * SATURATION;
    let sector = degrees / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let lift = LIGHTNESS - chroma / 2.0;
    let byte = |channel: f32| ((channel + lift) * 255.0).round() as u8;
    Rgba::rgb(byte(r), byte(g), byte(b))
}

enum Gesture {
    Idle,
    Pressing {
        x: f32,
        y: f32,
        since: Instant,
    },
    Panning {
        x: f32,
        y: f32,
    },
    Dragging {
        quad: QuadId,
        index: usize,
        style: QuadStyle,
        grab_x: f32,
        grab_y: f32,
    },
}

pub struct Rects {
    options: Options,
    board: Option<Board>,
    gesture: Gesture,
    cursor: Option<QuadId>,
}

impl Rects {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            board: None,
            gesture: Gesture::Idle,
            cursor: None,
        }
    }

    fn lift(&mut self, scene: &mut Scene, x: f32, y: f32) -> bool {
        let Some(board) = &mut self.board else {
            return false;
        };
        let Some(hit) = scene.hit_test(x, y) else {
            return false;
        };
        if hit.layer != board.base {
            return false;
        }
        let Some(index) = board.quads.iter().position(|quad| *quad == hit.quad) else {
            return false;
        };
        let [dx, dy] = scene[board.base].offset();
        let Some((rect, style)) = scene[board.base].quads.remove(hit.quad) else {
            return false;
        };
        let lifted = rect.at(rect.x + dx, rect.y + dy);
        let quad = scene[board.overlay]
            .quads
            .insert(lifted, LIFTED_BORDER.radius(RADIUS));
        self.gesture = Gesture::Dragging {
            quad,
            index,
            style,
            grab_x: x - lifted.x,
            grab_y: y - lifted.y,
        };
        true
    }

    fn drop_lifted(&mut self, scene: &mut Scene) {
        let Some(board) = &mut self.board else { return };
        if let Gesture::Dragging {
            quad, index, style, ..
        } = self.gesture
            && let Some((rect, _)) = scene[board.overlay].quads.remove(quad)
        {
            let [dx, dy] = scene[board.base].offset();
            board.quads[index] = scene[board.base]
                .quads
                .insert(rect.at(rect.x - dx, rect.y - dy), style);
        }
        self.gesture = Gesture::Idle;
    }

    fn pan(&mut self, scene: &mut Scene, dx: f32, dy: f32) {
        let Some(board) = &self.board else { return };
        let [x, y] = scene[board.base].offset();
        scene[board.base].set_offset([x + dx, y + dy]);
    }

    fn animate(&mut self, scene: &mut Scene, view: View, seconds: f32, frame: u64) {
        let Some(board) = &self.board else { return };

        let reach = 300.0;
        scene[board.base].set_offset([
            -reach * (1.0 + (seconds * 0.9).sin()),
            -reach * (1.0 + (seconds * 0.7).cos()),
        ]);

        let orbit = Rect::new(
            view.width / 2.0 + 150.0 * (seconds * 2.0).cos() - 30.0,
            view.height / 2.0 + 150.0 * (seconds * 2.0).sin() - 30.0,
            60.0,
            60.0,
        );
        match self.cursor {
            Some(cursor) => {
                scene[board.overlay].quads.set_rect(cursor, orbit);
            }
            None => {
                self.cursor = Some(
                    scene[board.overlay]
                        .quads
                        .insert(orbit, LIFTED_BORDER.radius(14.0)),
                );
            }
        }

        if self.options.burst.is_some_and(|frames| frame >= frames) {
            return;
        }
        for (index, quad) in board.quads.iter().take(self.options.churn).enumerate() {
            let rest = home(index, board.columns);
            let phase = seconds * 3.0 + index as f32;
            scene[board.base].quads.set_position(
                *quad,
                rest.x + 3.0 * phase.sin(),
                rest.y + 3.0 * phase.cos(),
            );
        }
    }
}

impl App for Rects {
    fn start(&mut self, cx: &mut Cx) {
        self.board = Some(Board::new(cx.scene, self.options.count));
        if self.options.auto {
            cx.request_frame();
        }
    }

    fn input(&mut self, cx: &mut Cx, input: Input) {
        match input {
            Input::Down {
                x,
                y,
                pointer: Pointer::Mouse,
            } => {
                if !self.lift(cx.scene, x, y) {
                    self.gesture = Gesture::Panning { x, y };
                }
            }
            Input::Down {
                x,
                y,
                pointer: Pointer::Touch(0),
            } => {
                self.gesture = Gesture::Pressing {
                    x,
                    y,
                    since: Instant::now(),
                };
                cx.request_frame();
            }
            Input::Move {
                x,
                y,
                pointer: Pointer::Mouse | Pointer::Touch(0),
            } => match self.gesture {
                Gesture::Pressing {
                    x: from_x,
                    y: from_y,
                    ..
                } => {
                    if (x - from_x).hypot(y - from_y) > TOUCH_SLOP {
                        self.gesture = Gesture::Panning { x, y };
                    }
                }
                Gesture::Panning {
                    x: from_x,
                    y: from_y,
                } => {
                    self.pan(cx.scene, x - from_x, y - from_y);
                    self.gesture = Gesture::Panning { x, y };
                }
                Gesture::Dragging {
                    quad,
                    grab_x,
                    grab_y,
                    ..
                } => {
                    if let Some(board) = &self.board {
                        cx.scene[board.overlay]
                            .quads
                            .set_position(quad, x - grab_x, y - grab_y);
                    }
                }
                Gesture::Idle => {}
            },
            Input::Up {
                pointer: Pointer::Mouse | Pointer::Touch(0),
                ..
            }
            | Input::Cancel => self.drop_lifted(cx.scene),
            Input::Down { .. } | Input::Move { .. } | Input::Up { .. } => {}
            Input::Scroll { dx, dy, .. } => self.pan(cx.scene, dx, dy),
            Input::Resize
            | Input::Pinch { .. }
            | Input::PinchEnd
            | Input::Life(_)
            | Input::LowMemory
            | Input::Back
            | Input::BackPreview(_)
            | Input::Key { .. }
            | Input::Text(_)
            | Input::Compose(_)
            | Input::Edit(_)
            | Input::MenuClosed
            | Input::Woken => {}
        }
    }

    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        if self.options.auto {
            self.animate(cx.scene, cx.view, tick.time.as_secs_f32(), tick.frame);
            return true;
        }
        if let Gesture::Pressing { x, y, since } = self.gesture {
            if since.elapsed() < LONG_PRESS {
                return true;
            }
            if !self.lift(cx.scene, x, y) {
                self.gesture = Gesture::Panning { x, y };
            }
        }
        false
    }
}

/// The entry point the `NativeActivity` glue calls, on a thread of its own.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(activity: aratu_shell::AndroidApp) {
    aratu_shell::set_activity(activity);
    let config = aratu_shell::Config {
        background: BACKGROUND,
        ..aratu_shell::Config::default()
    };
    let options = Options {
        count: 1_000,
        auto: true,
        ..Options::default()
    };
    if let Err(error) = aratu_shell::run(config, Rects::new(options)) {
        eprintln!("rects: {error}");
    }
}
