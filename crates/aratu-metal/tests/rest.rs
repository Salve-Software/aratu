//! Checks what the adaptive backend frees once frames stop.
#![expect(unsafe_code, reason = "asks Objective-C what is on the screen")]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    if mac::has_virtual_gpu() {
        return println!("skipped: a virtual GPU has its memory outside of this process");
    }
    mac::a_scene_that_was_busy_rests_on_layers_with_no_metal();
    println!("test a_scene_that_was_busy_rests_on_layers_with_no_metal ... ok");
    mac::a_large_scene_at_rest_keeps_only_what_it_shows();
    println!("test a_large_scene_at_rest_keeps_only_what_it_shows ... ok");
    mac::frames_that_overlap_hold_no_more_memory_than_frames_apart();
    println!("test frames_that_overlap_hold_no_more_memory_than_frames_apart ... ok");
    mac::a_long_page_needs_no_metal();
    println!("test a_long_page_needs_no_metal ... ok");
    mac::a_busy_scene_refuses_shapes_and_draws_them_once_it_is_calm();
    println!("test a_busy_scene_refuses_shapes_and_draws_them_once_it_is_calm ... ok");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ptr::NonNull;
    use std::thread::sleep;
    use std::time::Duration;

    use aratu_metal::{AdaptiveBackend, draws_shapes};
    use aratu_render::{FrameStart, WindowRenderer};
    use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene, ShapeTracks};
    use objc2::MainThreadMarker;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2_app_kit::NSView;
    use objc2_foundation::NSSize;
    use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
    use objc2_quartz_core::CATransaction;
    use raw_window_handle::{AppKitWindowHandle, RawWindowHandle};

    const WIDTH: u32 = 2_000;
    const HEIGHT: u32 = 1_500;
    const SURFACE: f64 = WIDTH as f64 * HEIGHT as f64 * 4.0 / 1e6;
    const PACE: Duration = Duration::from_millis(8);
    const RUSAGE_INFO_V2: i32 = 2;
    const RI_PHYS_FOOTPRINT: usize = 9;

    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }

    pub(crate) fn has_virtual_gpu() -> bool {
        let gpu = MTLCreateSystemDefaultDevice().expect("a GPU");
        gpu.name().to_string().contains("Paravirtual")
    }

    fn footprint() -> f64 {
        let mut usage = [0_u64; 64];
        let pid = std::process::id() as i32;
        // SAFETY: the buffer is longer than what this flavor writes.
        let failed = unsafe { proc_pid_rusage(pid, RUSAGE_INFO_V2, usage.as_mut_ptr()) };
        assert_eq!(failed, 0);
        usage[RI_PHYS_FOOTPRINT] as f64 / 1e6
    }

    fn settled() -> f64 {
        CATransaction::flush();
        sleep(Duration::from_millis(300));
        footprint()
    }

    // The system takes longer to give memory of the GPU back while others use it.
    fn settled_under(most: f64) -> f64 {
        let mut memory = settled();
        for _ in 0..10 {
            if memory < most {
                break;
            }
            memory = settled();
        }
        memory
    }

    struct Rig {
        backend: AdaptiveBackend,
        _view: Retained<NSView>,
        scene: Scene,
        layer: LayerId,
        quads: Vec<QuadId>,
        turn: f32,
    }

    impl Rig {
        fn new(boxes: usize, columns: usize) -> Self {
            let view = NSView::new(MainThreadMarker::new().expect("the main thread"));
            view.setFrameSize(NSSize::new(f64::from(WIDTH), f64::from(HEIGHT)));
            let handle = AppKitWindowHandle::new(NonNull::from(&*view).cast());
            let window = RawWindowHandle::AppKit(handle);
            let backend = AdaptiveBackend::new(window, WIDTH, HEIGHT).expect("a layer");
            let mut scene = Scene::new();
            let layer = scene.push_layer();
            let style = QuadStyle::fill(Rgba::BLACK);
            let quads = (0..boxes).map(|at| {
                let [x, y] = [at % columns, at / columns].map(|at| at as f32 * 10.0);
                scene[layer].quads.insert(Rect::new(x, y, 8.0, 8.0), style)
            });
            let quads = quads.collect();
            Self {
                backend,
                _view: view,
                scene,
                layer,
                quads,
                turn: 0.0,
            }
        }

        fn is_on_metal(&self) -> bool {
            !self.backend.plays_tracks()
        }

        fn frame(&mut self) {
            autoreleasepool(|_| {
                while self.backend.begin_frame() != FrameStart::Ready {
                    sleep(Duration::from_millis(1));
                }
                self.backend.sync(&mut self.scene, 1.0);
                self.backend.render(Rgba::WHITE);
                self.backend.present();
            });
        }

        fn move_all(&mut self) {
            self.turn += 1.0;
            for (at, quad) in self.quads.iter().enumerate() {
                let [x, y] = [at % 100, at / 100].map(|at| at as f32 * 10.0);
                let quads = &mut self.scene[self.layer].quads;
                quads.set_position(*quad, x + self.turn % 2.0, y);
            }
            self.frame();
        }

        fn be_busy(&mut self, pace: Duration) {
            for frame in 0..400 {
                self.move_all();
                sleep(pace);
                if self.is_on_metal() && frame > 20 {
                    return;
                }
            }
            panic!("Metal never drew the scene");
        }
    }

    pub(crate) fn a_scene_that_was_busy_rests_on_layers_with_no_metal() {
        let mut rig = Rig::new(1_000, 100);
        rig.frame();
        assert!(!rig.is_on_metal());
        let calm = footprint();
        for round in 0..3 {
            rig.be_busy(PACE);
            let busy = footprint();
            assert!(busy > calm + 30.0, "round {round}: {calm}, then {busy} MB");

            assert!(rig.backend.enter_idle(), "one more frame, for layers");
            rig.frame();
            assert!(!rig.is_on_metal());
            assert!(!rig.backend.enter_idle());
            let rested = settled_under(calm + 10.0);
            println!("{calm:.0} MB, then {busy:.0}, and {rested:.0} at rest");
            let kept = rested - calm;
            assert!(kept < 10.0, "round {round}: {calm}, {busy}, {rested} MB");
        }
    }

    pub(crate) fn a_large_scene_at_rest_keeps_only_what_it_shows() {
        let mut rig = Rig::new(10_000, 100);
        rig.be_busy(PACE);
        let busy = footprint();
        assert!(!rig.backend.enter_idle(), "it stays on Metal");
        let one_less = busy - 0.9 * SURFACE;
        let rested = settled_under(one_less);
        println!("{busy:.0} MB, and {rested:.0} at rest");
        assert!(rested < one_less, "{busy}, then {rested} MB");
        rig.be_busy(PACE);
    }

    pub(crate) fn a_long_page_needs_no_metal() {
        let before = settled();
        let mut rig = Rig::new(20_000, 4);
        for frame in 0..200_u16 {
            rig.scene[rig.layer].set_offset([0.0, -25.0 * f32::from(frame)]);
            rig.frame();
            assert!(!rig.is_on_metal(), "frame {frame}");
        }
        let after = settled();
        println!("{before:.0} MB, and {after:.0} with 20,000 boxes");
        assert!(after < before + 20.0, "{before}, then {after} MB");
    }

    pub(crate) fn a_busy_scene_refuses_shapes_and_draws_them_once_it_is_calm() {
        let mut rig = Rig::new(1_000, 100);
        let shapes = ShapeTracks {
            room: [10.0, 10.0],
            shapes: Vec::new(),
        };
        rig.scene[rig.layer].set_shapes(Some(shapes));
        rig.frame();
        assert!(draws_shapes());
        for _ in 0..20 {
            rig.move_all();
            sleep(PACE);
        }
        assert!(!draws_shapes(), "the app is to paint them itself");
        assert!(!rig.is_on_metal(), "until it did, they are shown");
        rig.scene[rig.layer].set_shapes(None);
        rig.be_busy(PACE);
        assert!(!draws_shapes());
        assert!(rig.backend.enter_idle());
        rig.frame();
        assert!(draws_shapes());
    }

    pub(crate) fn frames_that_overlap_hold_no_more_memory_than_frames_apart() {
        let mut rig = Rig::new(1_000, 100);
        rig.be_busy(PACE);
        let apart = footprint();
        for _ in 0..10 {
            rig.be_busy(Duration::ZERO);
        }
        let overlapping = footprint();
        println!("{apart:.0} MB apart, and {overlapping:.0} overlapping");
        let more = overlapping - apart;
        assert!(more < SURFACE + 15.0, "{apart}, then {overlapping} MB");
    }
}
