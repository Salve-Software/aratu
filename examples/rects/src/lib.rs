//! A board of rectangles to drag and pan, written on the shell and the scene, without elements.

mod board;

use std::str::FromStr;
use std::time::{Duration, Instant};

use aratu_scene::{QuadId, Rect, Rgba, Scene};
use aratu_shell::{App, Config, Cx, Error, Input, Pointer, Tick, View};
use support::Arguments;

pub use board::Board;
use board::LiftedQuad;

const USAGE: &str = "\
  --count N        rectangles on the board (default 100000, or 1000 on Android)
  --churn N        with --auto, also move N rectangles in every frame
  --burst N        with --churn, stop moving them after N frames
  --size WxH       size of the window in points (default 1200x800)
  --screenshot P   render one frame to a PNG file and exit";

pub const BACKGROUND: Rgba = Rgba::hex(0x0f172a);

const DEFAULT_COUNT: usize = if cfg!(target_os = "android") {
    1_000
} else {
    100_000
};
const LONG_PRESS: Duration = Duration::from_millis(250);
const TOUCH_SLOP: f32 = 8.0;

/// A size in points, written as `1200x800`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: 1_200.0,
            height: 800.0,
        }
    }
}

impl FromStr for Size {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (width, height) = text.split_once('x').ok_or(())?;
        Ok(Self {
            width: width.parse().map_err(|_| ())?,
            height: height.parse().map_err(|_| ())?,
        })
    }
}

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(DEFAULT_COUNT);
    let churn = arguments.option("--churn").unwrap_or(0);
    let burst = arguments.option("--burst").unwrap_or(u64::MAX);
    let size: Size = arguments.option("--size").unwrap_or_default();
    let options = arguments.finish(USAGE);
    let config = Config {
        title: format!("Aratu: {count} quads"),
        background: BACKGROUND,
        size: (size.width, size.height),
        ..Config::default()
    };
    let animation = options.auto.then_some(Animation {
        churn,
        burst,
        orbiter: None,
    });
    let app = Rects {
        count,
        animation,
        board: None,
        gesture: Gesture::Idle,
    };
    let report = aratu_shell::run(options.apply(config), app)?;
    options.print(&report);
    Ok(())
}

struct Animation {
    churn: usize,
    burst: u64,
    orbiter: Option<QuadId>,
}

impl Animation {
    fn advance(&mut self, scene: &mut Scene, board: &Board, view: View, tick: Tick) {
        let seconds = tick.time.as_secs_f32();
        board.sway(scene, seconds);
        let (sin, cos) = (seconds * 2.0).sin_cos();
        let orbit = Rect::new(
            view.width / 2.0 + 150.0 * cos - 30.0,
            view.height / 2.0 + 150.0 * sin - 30.0,
            60.0,
            60.0,
        );
        board.orbit(scene, &mut self.orbiter, orbit);
        if tick.frame < self.burst {
            board.wobble(scene, self.churn, seconds);
        }
    }
}

enum Gesture {
    Idle,
    Pressing { x: f32, y: f32, since: Instant },
    Panning { x: f32, y: f32 },
    Dragging(LiftedQuad),
}

struct Rects {
    count: usize,
    animation: Option<Animation>,
    board: Option<Board>,
    gesture: Gesture,
}

impl Rects {
    fn begin_drag_or_pan(&mut self, scene: &mut Scene, x: f32, y: f32) {
        let board = self.board.as_ref();
        let lifted = board.and_then(|board| board.lift(scene, x, y));
        self.gesture = lifted.map_or(Gesture::Panning { x, y }, Gesture::Dragging);
    }

    fn pointer_moved(&mut self, scene: &mut Scene, x: f32, y: f32) {
        let Some(board) = &self.board else { return };
        match &self.gesture {
            Gesture::Idle => {}
            Gesture::Pressing {
                x: start_x,
                y: start_y,
                ..
            } => {
                if (x - start_x).hypot(y - start_y) > TOUCH_SLOP {
                    self.gesture = Gesture::Panning { x, y };
                }
            }
            Gesture::Panning {
                x: last_x,
                y: last_y,
            } => {
                board.pan(scene, x - last_x, y - last_y);
                self.gesture = Gesture::Panning { x, y };
            }
            Gesture::Dragging(lifted) => board.drag(scene, lifted, x, y),
        }
    }

    fn pointer_released(&mut self, scene: &mut Scene) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        if let (Gesture::Dragging(lifted), Some(board)) = (gesture, &mut self.board) {
            board.release(scene, lifted);
        }
    }
}

impl App for Rects {
    fn start(&mut self, cx: &mut Cx) {
        self.board = Some(Board::new(cx.scene, self.count));
        if self.animation.is_some() {
            cx.request_frame();
        }
    }

    fn input(&mut self, cx: &mut Cx, input: Input) {
        match input {
            Input::Down {
                x,
                y,
                pointer: Pointer::Mouse,
            } => self.begin_drag_or_pan(cx.scene, x, y),
            Input::Down {
                x,
                y,
                pointer: Pointer::Touch(0),
            } => {
                let since = Instant::now();
                self.gesture = Gesture::Pressing { x, y, since };
                cx.request_frame();
            }
            Input::Move {
                x,
                y,
                pointer: Pointer::Mouse | Pointer::Touch(0),
            } => self.pointer_moved(cx.scene, x, y),
            Input::Up {
                pointer: Pointer::Mouse | Pointer::Touch(0),
                ..
            }
            | Input::Cancel => self.pointer_released(cx.scene),
            Input::Scroll { dx, dy, .. } => {
                if let Some(board) = &self.board {
                    board.pan(cx.scene, dx, dy);
                }
            }
            _ => {}
        }
    }

    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        if let (Some(animation), Some(board)) = (&mut self.animation, &self.board) {
            animation.advance(cx.scene, board, cx.view, tick);
            return true;
        }
        if let Gesture::Pressing { x, y, since } = self.gesture {
            if since.elapsed() < LONG_PRESS {
                return true;
            }
            self.begin_drag_or_pan(cx.scene, x, y);
        }
        false
    }
}

aratu_shell::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_written_as_width_by_height() {
        let size = Size {
            width: 800.0,
            height: 600.5,
        };
        assert_eq!("800x600.5".parse(), Ok(size));
        assert_eq!("800".parse::<Size>(), Err(()));
    }
}
