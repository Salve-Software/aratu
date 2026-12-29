//! A film as an element.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_system::keep_awake;
use aratu_ui::{
    AppState, Element, ElementRef, Fit, HitTest, ImageSource, IntoProp, Rgba, Signal, app_state,
    column, effect, element_ref, image, memo, on_cleanup, prefers_reduced_motion, show, signal,
    sleep, spawn, untrack,
};

use crate::Player;

const USUAL_RATIO: f32 = 16.0 / 9.0;
const HALF: f32 = 0.5;
// What only passes by does not begin.
const PAUSE_BEFORE_PLAYING: Duration = Duration::from_millis(200);

/// A film that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Video {
    player: Player,
    poster: Option<ImageSource>,
    fit: Fit,
    plays_by_itself: bool,
    frame: Element,
}

/// Shows the film of a player, in a box of 16 by 9 as wide as there is room, unless its size is set. It
/// stops as it leaves the screen, and takes no more than an image until it plays.
#[track_caller]
pub fn video(player: Player) -> Video {
    Video {
        player,
        poster: None,
        fit: Fit::Contain,
        plays_by_itself: false,
        frame: column()
            .aspect_ratio(USUAL_RATIO)
            .background(Rgba::BLACK)
            .clip(),
    }
}

impl Video {
    /// Shows an image until the film begins.
    pub fn poster(mut self, poster: impl Into<ImageSource>) -> Self {
        self.poster = Some(poster.into());
        self
    }

    /// Sets how the film and its poster go in the box: all of them is in it by default, and `Fit::Cover`
    /// fills it and cuts what is too much.
    pub fn fit(mut self, fit: Fit) -> Self {
        self.fit = fit;
        self
    }

    /// Plays by itself with no sound, again and again, while half of it is on the screen: for a feed. A tap
    /// may set the volume. Who asked for less motion gets the poster, until something calls `play`.
    pub fn autoplay(mut self) -> Self {
        self.plays_by_itself = true;
        self
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.framed(|frame| frame.size(width, height))
    }

    pub fn width<Kind>(self, width: impl IntoProp<f32, Kind>) -> Self {
        self.framed(|frame| frame.width(width))
    }

    pub fn height<Kind>(self, height: impl IntoProp<f32, Kind>) -> Self {
        self.framed(|frame| frame.height(height))
    }

    /// Takes a share of the room that is left, as `flex` does of any element.
    pub fn flex<Kind>(self, share: impl IntoProp<f32, Kind>) -> Self {
        self.framed(|frame| frame.flex(share))
    }

    /// Sets the ratio of width to height, used when only one of them is set.
    pub fn aspect_ratio(self, ratio: f32) -> Self {
        self.framed(|frame| frame.aspect_ratio(ratio))
    }

    pub fn radius(self, radius: f32) -> Self {
        self.framed(|frame| frame.radius(radius))
    }

    fn framed(mut self, change: impl FnOnce(Element) -> Element) -> Self {
        self.frame = change(self.frame);
        self
    }
}

impl From<Video> for Element {
    #[track_caller]
    fn from(video: Video) -> Self {
        let Video {
            player,
            poster,
            fit,
            plays_by_itself,
            frame,
        } = video;
        let (stage, room) = (element_ref(), signal([0.0; 2]));
        let least = if plays_by_itself { HALF } else { 0.0 };
        let is_in_sight = stage.in_sight(least);
        follow_viewers(player, is_in_sight);
        if plays_by_itself {
            play_at_rest(player, stage, is_in_sight);
        }
        keep_awake(move || player.is_playing() && player.shows_film() && player.volume() > 0.0);
        let has_room = move || room.with(|[width, height]| *width > 0.0 && *height > 0.0);
        let is_wanted = move || has_room() && player.needs_view();
        let film = show(is_wanted, move || film_in(player, fit, room));
        let mut stage = column().reference(stage).measure(room);
        stage = stage.child(film.absolute().inset(0.0));
        if let Some(poster) = poster {
            let image = move || image(poster.clone()).fit(fit).fill();
            let poster = show(move || !player.shows_film(), image);
            stage = stage.child(poster.absolute().inset(0.0));
        }
        frame.child(stage.absolute().inset(0.0))
    }
}

fn follow_viewers(player: Player, is_in_sight: Signal<bool>) {
    let was_seen = Rc::new(Cell::new(false));
    let last_seen = Rc::clone(&was_seen);
    player.note_element(true);
    on_cleanup(move || {
        if last_seen.replace(false) {
            player.note_viewer(false);
        }
        player.note_element(false);
    });
    effect(move || {
        let is_seen = is_in_sight.get();
        if was_seen.replace(is_seen) != is_seen {
            untrack(|| player.note_viewer(is_seen));
        }
    });
}

fn play_at_rest(player: Player, stage: ElementRef, is_in_sight: Signal<bool>) {
    player.set_volume(0.0);
    player.set_looping(true);
    let may_play = memo(move || {
        let is_hidden = app_state() == AppState::Hidden;
        is_in_sight.get() && !is_hidden && !prefers_reduced_motion()
    });
    effect(move || {
        if may_play.get() {
            spawn(async move {
                sleep(PAUSE_BEFORE_PLAYING).await;
                while stage.is_coasting() {
                    sleep(PAUSE_BEFORE_PLAYING).await;
                }
                player.play();
            });
        }
    });
}

fn fitted(fit: Fit, film: [f32; 2], room: [f32; 2]) -> [f32; 4] {
    let [across, down] = [room[0] / film[0], room[1] / film[1]];
    let scale = match fit {
        Fit::Contain => across.min(down),
        Fit::Cover => across.max(down),
        Fit::Center => 1.0,
        Fit::Fill => return [0.0, 0.0, room[0], room[1]],
    };
    let [width, height] = film.map(|side| side * scale);
    let [left, top] = [(room[0] - width) / 2.0, (room[1] - height) / 2.0];
    [left, top, width, height]
}

// The compositor of Android follows a view that is scaled in the same frame, and one that is laid out
// again some frames later. So there the view keeps the size that it had at first.
fn film_in(player: Player, fit: Fit, room: Signal<[f32; 2]>) -> Element {
    let place = move || {
        let room = room.get();
        player
            .film_size()
            .map_or([0.0, 0.0, room[0], room[1]], |film| fitted(fit, film, room))
    };
    let view = player.film_view().absolute().hit_test(HitTest::Nothing);
    if cfg!(target_os = "android") {
        let [width, height] = room.get_untracked();
        let scale = move || {
            let [.., wide, tall] = place();
            [wide / width, tall / height]
        };
        let offset = move || {
            let [left, top, wide, tall] = place();
            [left + (wide - width) / 2.0, top + (tall - height) / 2.0]
        };
        let view = view.top(0.0).left(0.0).size(width, height);
        view.offset(offset).scale_axes(scale)
    } else {
        view.left(move || place()[0])
            .top(move || place()[1])
            .width(move || place()[2])
            .height(move || place()[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_goes_in_its_box_in_each_way() {
        let (film, room) = ([1920.0, 1080.0], [320.0, 320.0]);
        let at = |fit| fitted(fit, film, room);
        assert_eq!(at(Fit::Contain), [0.0, 70.0, 320.0, 180.0]);
        let [left, top, width, height] = at(Fit::Cover);
        assert_eq!((top, height), (0.0, 320.0));
        assert!((width - 568.9).abs() < 0.1 && (left + 124.4).abs() < 0.1);
        assert_eq!(at(Fit::Fill), [0.0, 0.0, 320.0, 320.0]);
        assert_eq!(at(Fit::Center), [-800.0, -380.0, 1920.0, 1080.0]);
    }
}
