//! Screens that are set all at once.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::{Layer, Placement, Scene};
use aratu_shell::{BackEdge, BackPreview};

use super::{COLORS, WIDTH, flush, moved, screen, settle, shown};
use crate::back::{go_back, preview};
use crate::host::wishes::take_requests;
use crate::tests::seeds;
use crate::{
    BackLook, Curve, Headless, Scope, ScreenLook, Stack, StackTransition, Transition, animation,
    mount, on_cleanup, scope, signal, stack, text_input,
};

struct App {
    nav: Stack<usize>,
    scene: Scene,
    scope: Scope,
    built: Rc<RefCell<Vec<usize>>>,
    gone: Rc<RefCell<Vec<usize>>>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.scope.dispose();
    }
}

impl App {
    fn open(nav: Stack<usize>) -> Self {
        let (built, gone) = <(Rc<RefCell<Vec<usize>>>, Rc<RefCell<Vec<usize>>>)>::default();
        let (builds, ends) = (Rc::clone(&built), Rc::clone(&gone));
        let screens = move |color| {
            builds.borrow_mut().push(color);
            let ends = Rc::clone(&ends);
            on_cleanup(move || ends.borrow_mut().push(color));
            screen(color % COLORS.len())
        };
        let (scope, root) = scope(|| stack(nav, screens));
        let mut scene = Scene::new();
        mount(&mut scene, root, WIDTH, 800.0, 1.0);
        Self {
            nav,
            scene,
            scope,
            built,
            gone,
        }
    }

    fn pass(&mut self, seconds: f32) {
        animation::advance(seconds);
        flush(&mut self.scene);
    }

    fn colors(&self) -> Vec<usize> {
        shown(&self.scene).iter().map(|(color, _)| *color).collect()
    }

    fn settle(&mut self) {
        settle(&mut self.scene);
    }
}

#[test]
fn a_stack_starts_with_all_its_screens() {
    let mut app = App::open(Stack::with_screens(0, [1, 2]));
    assert_eq!(shown(&app.scene), [(2, 0.0)]);
    assert!(!animation::needs_frames(), "nothing moves");
    assert_eq!(app.nav.depth(), 3);
    assert!(app.nav.pop());
    app.settle();
    assert_eq!(shown(&app.scene), [(1, 0.0)]);
}

#[test]
fn a_screen_comes_over_the_one_whose_place_it_takes() {
    for others in [&[0][..], &[]] {
        let mut app = App::open(Stack::with_screens(0, others.iter().map(|_| 1)));
        let before = others.len();
        let kept = others.iter().copied();
        app.nav.set(kept.chain([2]));
        app.pass(0.05);
        assert_eq!(
            app.colors(),
            [before, 2],
            "the one that was there is under it"
        );
        assert!(app.gone.borrow().is_empty());
        app.settle();
        assert_eq!(shown(&app.scene), [(2, 0.0)]);
        assert_eq!(*app.gone.borrow(), [before]);
        assert_eq!(app.nav.depth(), before + 1);
    }
}

#[test]
fn a_screen_with_others_below_comes_over_the_last_one() {
    let mut app = App::open(Stack::new(0));
    app.nav.set([0, 1, 2]);
    assert_eq!(app.nav.depth(), 3);
    app.pass(0.05);
    assert_eq!(app.colors(), [0, 2], "the one between is not seen");
    app.settle();
    assert_eq!(app.colors(), [2]);

    app.nav.pop();
    app.pass(0.05);
    assert_eq!(app.colors(), [1, 2]);
    app.settle();
    assert_eq!((app.colors(), app.nav.depth()), (vec![1], 2));
    assert_eq!(*app.built.borrow(), [0, 1, 2], "each one once");
}

#[test]
fn the_last_screen_leaves_from_over_one_that_was_open() {
    let mut app = App::open(Stack::with_screens(0, [1, 2, 3]));
    app.nav.set([0, 1]);
    app.pass(0.05);
    assert_eq!(app.colors(), [1, 3], "the one between is not seen");
    app.settle();
    assert_eq!((app.colors(), app.nav.depth()), (vec![1], 2));
    let mut gone = app.gone.take();
    gone.sort_unstable();
    assert_eq!(gone, [2, 3]);
}

#[test]
fn another_screen_is_said_once_it_has_come_and_not_one_that_stays() {
    let mut app = App::open(Stack::with_screens(0, [1]));
    take_requests();
    app.nav.set([0, 2]);
    app.pass(0.01);
    assert!(!take_requests().shows_another_screen, "not on its way");
    app.settle();
    assert!(
        take_requests().shows_another_screen,
        "as deep as the other was"
    );
    app.nav.set([3, 0, 2]);
    app.pass(0.01);
    assert!(!take_requests().shows_another_screen);
}

#[test]
fn a_field_keeps_the_keyboard_only_while_its_screen_stays() {
    let (nav, is_focused) = (Stack::new(1), signal(true));
    let mut app = Headless::new(WIDTH, 800.0, 1.0, move || {
        stack(nav, move |number| match number {
            1 => text_input(signal(String::new())).focused(is_focused),
            _ => screen(number),
        })
    });
    app.settle();
    nav.set([0, 1]);
    app.settle();
    assert!(is_focused.get(), "it is still on top");
    nav.set([0, 2]);
    app.advance(0.01);
    assert!(!is_focused.get(), "as soon as it starts to go");
}

#[test]
fn no_screens_at_all_change_nothing() {
    let mut app = App::open(Stack::with_screens(0, [1]));
    app.nav.set([]);
    app.pass(0.01);
    assert_eq!((app.colors(), app.nav.depth()), (vec![1], 2));
}

#[test]
fn a_change_goes_on_when_the_ones_below_change_on_its_way() {
    let mut app = App::open(Stack::new(0));
    app.nav.push(1);
    app.pass(0.1);
    let before = shown(&app.scene);
    app.nav.set([2, 3, 1]);
    flush(&mut app.scene);
    let after = shown(&app.scene);
    assert_eq!(before.last(), after.last(), "it does not jump");
    app.settle();
    assert_eq!((app.colors(), app.nav.depth()), (vec![1], 3));
}

#[test]
fn nothing_moves_when_the_last_screen_stays() {
    let mut app = App::open(Stack::with_screens(0, [1, 2]));
    app.nav.set([3, 2]);
    app.pass(0.0);
    assert_eq!(shown(&app.scene), [(2, 0.0)]);
    app.pass(0.01);
    assert!(!animation::needs_frames());
    assert_eq!(*app.built.borrow(), [0, 1, 2, 3]);
    app.nav.pop();
    app.settle();
    assert_eq!((app.colors(), app.nav.depth()), (vec![3], 1));
}

#[test]
fn two_screens_that_change_places_are_the_same_ones() {
    let mut app = App::open(Stack::with_screens(0, [1]));
    app.nav.set([1, 0]);
    app.pass(0.05);
    let mut colors = app.colors();
    colors.sort_unstable();
    assert_eq!(colors, [0, 1]);
    app.settle();
    assert_eq!(shown(&app.scene), [(0, 0.0)]);
    assert!(app.gone.borrow().is_empty());
    assert_eq!(*app.built.borrow(), [0, 1]);
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % limit
    }

    fn change(&mut self, nav: Stack<usize>, open: &mut Vec<usize>, next: &mut usize) {
        match self.below(9) {
            0 | 1 => {
                open.push(*next);
                nav.push(*next);
                *next += 1;
            }
            2 => {
                assert_eq!(nav.pop(), open.len() > 1);
                open.truncate((open.len() - 1).max(1));
            }
            3 => {
                assert_eq!(nav.pop_to_root(), open.len() > 1);
                open.truncate(1);
            }
            4..=6 => self.gesture(open),
            _ => {
                let mut left = std::mem::take(open);
                for _ in 0..=self.below(4) {
                    let is_kept = !left.is_empty() && self.below(3) > 0;
                    open.push(if is_kept {
                        left.remove(self.below(left.len()))
                    } else {
                        *next += 1;
                        *next - 1
                    });
                }
                nav.set(open.iter().copied());
            }
        }
    }

    fn gesture(&mut self, open: &mut Vec<usize>) {
        match self.below(6) {
            0 => {
                let edges = [None, Some(BackEdge::Left), Some(BackEdge::Right)];
                preview(BackPreview::Began(edges[self.below(3)]));
            }
            1..=3 => preview(moved(self.below(11) as f32 / 10.0)),
            4 => preview(BackPreview::Cancelled),
            _ => {
                assert_eq!(go_back(), open.len() > 1);
                open.truncate((open.len() - 1).max(1));
            }
        }
    }
}

fn with_a_look_on_some(nav: Stack<usize>) -> Stack<usize> {
    nav.back_look(move |gesture| {
        let leaving = ScreenLook {
            scale: 1.0 - 0.5 * gesture.progress,
            opacity: 1.0 - gesture.completion,
            radius: 9.0,
            ..ScreenLook::default()
        };
        let look = BackLook {
            leaving,
            ..BackLook::default()
        };
        Some(look).filter(|_| !nav.depth().is_multiple_of(3))
    })
}

#[test]
fn a_stack_changed_at_random_ends_with_the_screens_it_was_given() {
    let fades = StackTransition::new(Transition::fade(), Transition::fade())
        .enter(0.5, Curve::EASE_OUT)
        .exit(0.4, Curve::EASE_IN);
    let transitions = [StackTransition::slide(), fades, fades.enters_in_front()];
    for seed in seeds(300) {
        let mut random = Random(seed);
        let nav = Stack::new(0).transition(transitions[random.below(3)]);
        let has_looks = random.below(2) > 0;
        let mut app = App::open(if has_looks {
            with_a_look_on_some(nav)
        } else {
            nav
        });
        let (mut open, mut next) = (vec![0], 1);
        for _ in 0..16 {
            random.change(app.nav, &mut open, &mut next);
            app.pass(random.below(400) as f32 / 1000.0);
            assert_eq!(app.nav.depth(), open.len(), "seed {seed}");
            if random.below(3) > 0 {
                continue;
            }
            preview(BackPreview::Cancelled);
            app.settle();
            let top = open[open.len() - 1] % COLORS.len();
            assert_eq!(shown(&app.scene), [(top, 0.0)], "seed {seed}");
            let layers = app.scene.layers().iter().map(Layer::placement);
            let mut seen = layers.filter(|place| place.opacity > 0.0);
            assert!(
                seen.all(|place| place == Placement::default()),
                "seed {seed}"
            );
            let mut mounted = app.built.borrow().clone();
            mounted.retain(|screen| !app.gone.borrow().contains(screen));
            mounted.sort_unstable();
            let mut wanted = open.clone();
            wanted.sort_unstable();
            assert_eq!(mounted, wanted, "seed {seed}: each one once");
        }
    }
}
