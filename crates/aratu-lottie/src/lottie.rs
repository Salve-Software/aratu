//! The builder of an animation, and the element that it becomes.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use aratu_ui::{
    Element, Fit, Ignorable, IntoProp, IntoText, Length, Rgba, Role, Side, element_ref, one_of,
    row, signal, spawn, window_size,
};

use crate::parts::Parts;
use crate::play::{Painted, Play};
use crate::player::{Clock, Player};
use crate::ready::{Asked, Loaded};
use crate::source::LottieSource;

const NARROWEST_PHONE: f32 = 320.0;

/// An animation of a Lottie file. It becomes an element when it is added to a parent.
#[must_use = "an animation does nothing until it is a child of an element"]
pub struct Lottie {
    source: Result<LottieSource, Box<dyn Fn() -> LottieSource>>,
    how: How,
}

type Reader<T> = Box<dyn Fn() -> T>;

pub(crate) struct How {
    pub(crate) is_looping: bool,
    pub(crate) speed: f32,
    between: Option<[String; 2]>,
    pub(crate) playing: Option<Reader<bool>>,
    pub(crate) progress: Option<Reader<f32>>,
    colors: Vec<(String, Rc<dyn Fn() -> Rgba>)>,
    fit: Fit,
    size: [Option<f32>; 2],
    label: Option<Reader<String>>,
    pub(crate) on_end: Cell<Option<Box<dyn FnMut()>>>,
}

/// Plays a Lottie file once, when it comes into view. It has the size that the file says, but is never wider
/// than the space that it is given.
///
/// ```no_run
/// # use aratu_lottie::{LottieSource, lottie};
/// # use aratu_ui::{Element, Rgba, column, signal};
/// # const SAVED: &[u8] = b"{}"; // include_bytes!("saved.json")
/// # fn page() -> Element {
/// let is_saving = signal(true);
/// column()
///     .child(lottie(SAVED).width(96.0).label("Saved"))
///     .child(lottie(LottieSource::url("https://example.org/boat.json")).looping().playing(is_saving))
///     .child(lottie(SAVED).color("Circle", Rgba::hex(0x2f6fed)).speed(1.5))
/// # }
/// ```
pub fn lottie<Kind>(source: impl IntoProp<LottieSource, Kind>) -> Lottie {
    Lottie {
        source: source.into_prop().split(),
        how: How {
            is_looping: false,
            speed: 1.0,
            between: None,
            playing: None,
            progress: None,
            colors: Vec::new(),
            fit: Fit::Contain,
            size: [None; 2],
            label: None,
            on_end: Cell::new(None),
        },
    }
}

impl Lottie {
    /// Plays it in a loop.
    pub fn looping(mut self) -> Self {
        self.how.is_looping = true;
        self
    }

    /// Sets the speed: 2.0 is twice as fast, and -1.0 plays it backwards.
    pub fn speed(mut self, times: f32) -> Self {
        self.how.speed = times;
        self
    }

    /// Plays only from the start of one marker of the file to the end of another, by their names. Both may be
    /// the same marker.
    pub fn between(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.how.between = Some([from.into(), to.into()]);
        self
    }

    /// Pauses it while this is `false`. Then it goes on, or starts again if it had ended.
    pub fn playing<Kind>(mut self, playing: impl IntoProp<bool, Kind>) -> Self {
        self.how.playing = Some(playing.into_reader());
        self
    }

    /// Follows a value instead of the time: 0.0 is the start and 1.0 the end, as for a scroll or a drag.
    pub fn progress<Kind>(mut self, part: impl IntoProp<f32, Kind>) -> Self {
        self.how.progress = Some(part.into_reader());
        self
    }

    /// Replaces the color of a layer, a group, a fill or a stroke, by its name in the file. Names around it tell it
    /// apart from others, as `Boat/Hull/Fill 1`. `theme::accent` makes it follow the theme.
    pub fn color<Kind>(
        mut self,
        name: impl Into<String>,
        color: impl IntoProp<Rgba, Kind>,
    ) -> Self {
        let color = Rc::from(color.into_reader());
        self.how.colors.push((name.into(), color));
        self
    }

    /// Sets how it fills a box with another aspect ratio. By default all of it is visible.
    pub fn fit(mut self, fit: Fit) -> Self {
        self.how.fit = fit;
        self
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// Sets the width in points. Without a `height`, the aspect ratio of the file sets that.
    pub fn width(mut self, points: f32) -> Self {
        self.how.size[0] = Some(points);
        self
    }

    /// Sets the height in points. Without a `width`, the aspect ratio of the file sets that.
    pub fn height(mut self, points: f32) -> Self {
        self.how.size[1] = Some(points);
        self
    }

    /// Describes it for screen readers, which skip it without a label.
    pub fn label<Kind>(mut self, label: impl IntoText<Kind>) -> Self {
        self.how.label = Some(label.into_text_reader());
        self
    }

    /// Calls `over` whenever it has played to its end. With `looping` or `progress` that never happens.
    pub fn on_end<R: Ignorable>(self, mut over: impl FnMut() -> R + 'static) -> Self {
        self.how.on_end.set(Some(Box::new(move || {
            over();
        })));
        self
    }
}

impl From<Lottie> for Element {
    fn from(Lottie { source, mut how }: Lottie) -> Self {
        let label = how.label.take();
        let how = Rc::new(how);
        let shown = match source {
            Ok(source) => how.shown(source),
            Err(read) => {
                let how = Rc::clone(&how);
                one_of(read, move |source| how.shown(source))
            }
        };
        match label {
            Some(label) => shown
                .accessibility_label(label)
                .accessibility_role(Role::Image),
            None => shown.accessibility_hidden(),
        }
    }
}

impl How {
    fn shown(self: &Rc<Self>, source: LottieSource) -> Element {
        let size = source.size();
        let asked = Asked {
            source,
            between: self.between.clone(),
            names: self.colors.iter().map(|(name, _)| name.clone()).collect(),
        };
        if let Some(loaded) = asked.at_once() {
            return self.played_in_its_box(loaded);
        }
        let loaded = signal(None::<Loaded>);
        spawn(async move { loaded.set(Some(asked.load().await)) });
        let how = Rc::clone(self);
        match size {
            Some(size) => {
                let played = move |loaded: Option<Loaded>| match loaded.and_then(Loaded::parts) {
                    Some(parts) => how.played(parts),
                    None => row(),
                };
                self.sized(one_of(loaded, played), size)
            }
            None => one_of(loaded, move |loaded| match loaded {
                Some(loaded) => how.played_in_its_box(loaded),
                None => how.sized(row(), [0.0; 2]),
            }),
        }
    }

    fn played_in_its_box(self: &Rc<Self>, loaded: Loaded) -> Element {
        match loaded.parts() {
            Some(parts) => {
                let size = parts.stage.movie.size;
                self.sized(self.played(parts), size)
            }
            None => self.sized(row(), [0.0; 2]),
        }
    }

    fn sized(&self, element: Element, [width, height]: [f32; 2]) -> Element {
        let ratio = if height > 0.0 { width / height } else { 1.0 };
        match self.size {
            [Some(width), Some(height)] => element.size(width, height),
            [Some(width), None] => element.width(width).aspect_ratio(ratio),
            [None, Some(height)] => element.height(height).aspect_ratio(ratio),
            [None, None] => {
                let element = if width > NARROWEST_PHONE {
                    element.width(move || width.min(window_size()[0]))
                } else {
                    element.width(width)
                };
                let element = element.length(Side::MaxWidth, Length::Fraction(1.0));
                element.shrink(1.0).aspect_ratio(ratio)
            }
        }
    }

    fn played(self: &Rc<Self>, parts: Arc<Parts>) -> Element {
        let (size, handle) = (signal([0.0; 2]), element_ref());
        let ends = self.ends(&parts);
        let time = signal(ends[0]);
        let clock = match &self.progress {
            Some(_) => {
                let how = Rc::clone(self);
                Clock::Followed(Box::new(move || {
                    how.progress.as_ref().map_or(0.0, |part| part())
                }))
            }
            None => Clock::Own(time),
        };
        let colors = self.colors.iter().map(|(_, color)| {
            let color = Rc::clone(color);
            Box::new(move || color()) as Reader<Rgba>
        });
        let player = Player::new(parts, clock, (size, self.fit), colors.collect());
        let player = Rc::new(player);
        let play = Play::new(self, &player, (time, ends));
        play.begin_in_sight(handle);
        let shown = move |painted: Option<Painted>| match painted {
            Some(Painted(pictures)) => player.show(&pictures),
            None => row(),
        };
        let shown = one_of(play.painted, shown).measure(size).reference(handle);
        if matches!(self.fit, Fit::Cover | Fit::Center) {
            shown.clip()
        } else {
            shown
        }
    }

    fn ends(&self, parts: &Parts) -> [f32; 2] {
        let [first, last] = parts.played;
        if self.speed < 0.0 {
            [last, first]
        } else {
            [first, last]
        }
    }
}
