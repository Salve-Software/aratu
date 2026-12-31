//! Tests native views between layers. It has no harness because views must be created on the main
//! thread.
#![expect(unsafe_code, reason = "asks Objective-C what is on the screen")]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let cases: [(&str, fn()); 12] = [
        (
            "a_native_view_is_over_its_layer_and_under_the_next",
            mac::a_native_view_is_over_its_layer_and_under_the_next,
        ),
        (
            "a_native_view_goes_where_its_layer_goes",
            mac::a_native_view_goes_where_its_layer_goes,
        ),
        (
            "a_native_view_is_cut_with_its_layer",
            mac::a_native_view_is_cut_with_its_layer,
        ),
        (
            "a_native_view_is_cut_along_round_corners",
            mac::a_native_view_is_cut_along_round_corners,
        ),
        (
            "a_native_view_fades_and_grows_with_its_layer",
            mac::a_native_view_fades_and_grows_with_its_layer,
        ),
        (
            "a_native_view_is_as_round_as_its_box",
            mac::a_native_view_is_as_round_as_its_box,
        ),
        (
            "a_native_view_that_leaves_shows_what_was_under_it",
            mac::a_native_view_that_leaves_shows_what_was_under_it,
        ),
        (
            "what_comes_after_a_native_view_left_is_where_the_scene_has_it",
            mac::what_comes_after_a_native_view_left_is_where_the_scene_has_it,
        ),
        (
            "a_mask_in_another_one_over_a_native_view_is_where_the_scene_has_it",
            mac::a_mask_in_another_one_over_a_native_view_is_where_the_scene_has_it,
        ),
        (
            "a_material_is_as_large_and_as_round_as_its_box",
            mac::a_material_is_as_large_and_as_round_as_its_box,
        ),
        (
            "a_material_becomes_another_in_its_view_if_that_can_show_it",
            mac::a_material_becomes_another_in_its_view_if_that_can_show_it,
        ),
        (
            "glass_of_a_group_is_in_one_view_for_as_long_as_there_is_some",
            mac::glass_of_a_group_is_in_one_view_for_as_long_as_there_is_some,
        ),
    ];
    for (name, case) in cases {
        case();
        println!("test {name} ... ok");
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::rc::Rc;

    use aratu_metal::{LayerOffscreen, LayerTree, NativeView, SceneView};
    use aratu_scene::{
        Clip, GlassGroup, LayerId, MaskPart, Masking, Material, QuadId, QuadStyle, Radii, Rect,
        Rgba, Scene, Transform,
    };
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
    use objc2_app_kit::NSView;
    use objc2_core_graphics::CGColor;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use objc2_quartz_core::CALayer;

    const SIDE: u32 = 40;
    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const GREEN: Rgba = Rgba::rgb(0, 255, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    struct Set {
        scene: Scene,
        middle: LayerId,
        place: QuadId,
        stage: Rc<SceneView>,
        tree: LayerTree,
        camera: LayerOffscreen,
    }

    fn green(main: MainThreadMarker) -> Retained<NSView> {
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(3.0, 3.0));
        let view = NSView::initWithFrame(NSView::alloc(main), frame);
        view.setWantsLayer(true);
        // SAFETY: a view that wants a layer has one.
        let layer: Retained<CALayer> = unsafe { msg_send![&*view, layer] };
        layer.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 1.0, 0.0, 1.0)));
        view
    }

    impl Set {
        fn new() -> Self {
            let main = MainThreadMarker::new().expect("the main thread");
            let mut scene = Scene::new();
            let [below, middle, above] = [(); 3].map(|()| scene.push_layer());
            let whole = Rect::new(0.0, 0.0, SIDE as f32, SIDE as f32);
            scene[below].quads.insert(whole, QuadStyle::fill(RED));
            let place = Rect::new(10.0, 10.0, 20.0, 20.0);
            let place = scene[middle].quads.insert(place, QuadStyle::default());
            scene[middle].set_native_view(Some((5, place)));
            let corner = Rect::new(25.0, 25.0, 10.0, 10.0);
            scene[above].quads.insert(corner, QuadStyle::fill(BLUE));

            let stage = SceneView::offscreen(main);
            let tree = LayerTree::inside(Rc::clone(&stage));
            let camera = LayerOffscreen::new(&tree, SIDE, SIDE, 1.0).expect("a camera");
            stage.set_native_view(5, Some(NativeView::new(green)));
            Self {
                scene,
                middle,
                place,
                stage,
                tree,
                camera,
            }
        }

        fn colors<const N: usize>(&mut self, points: [[u32; 2]; N]) -> [Rgba; N] {
            self.tree.sync(&mut self.scene, 1.0);
            let pixels = self.camera.screenshot(&mut self.tree, Rgba::BLACK);
            points.map(|[x, y]| {
                let at = ((y * SIDE + x) * 4) as usize;
                Rgba([0, 1, 2, 3].map(|channel| pixels[at + channel]))
            })
        }
    }

    pub(crate) fn a_native_view_is_over_its_layer_and_under_the_next() {
        let mut set = Set::new();
        let shown = set.colors([[5, 5], [11, 11], [23, 28], [27, 27], [33, 33], [31, 20]]);
        assert_eq!(shown, [RED, GREEN, GREEN, BLUE, BLUE, RED]);
        let own = Rect::new(8.0, 8.0, 10.0, 10.0);
        let own = set.scene[set.middle]
            .quads
            .insert(own, QuadStyle::fill(BLUE));
        assert_eq!(
            set.colors([[9, 9], [11, 11]]),
            [BLUE, GREEN],
            "over its own"
        );
        set.scene[set.middle].quads.remove(own);
        assert_eq!(set.colors([[9, 9], [11, 11]]), [RED, GREEN]);
    }

    pub(crate) fn what_comes_after_a_native_view_left_is_where_the_scene_has_it() {
        let mut set = Set::new();
        let place = Rect::new(25.0, 25.0, 10.0, 10.0);
        let page = set.scene.order()[0];
        let bar = set.scene.insert_layer(Some(page));
        set.scene[bar].quads.insert(place, QuadStyle::fill(GREEN));
        assert_eq!(set.colors([[27, 27]]), [BLUE], "what is over the view");

        let page_over_it = set.scene.order()[2..].to_vec();
        for layer in page_over_it {
            set.scene.remove_layer(layer);
        }
        set.stage.set_native_view(5, None);
        assert_eq!(set.colors([[27, 27]]), [GREEN], "the view left");

        let row = set.scene.insert_layer(Some(page));
        set.scene[row].quads.insert(place, QuadStyle::fill(BLUE));
        assert_eq!(set.colors([[27, 27]]), [GREEN], "a row is under the bar");
    }

    pub(crate) fn a_mask_in_another_one_over_a_native_view_is_where_the_scene_has_it() {
        let mut set = Set::new();
        let mut around = None;
        for color in [RED, GREEN] {
            let [base, content] = [(); 2].map(|()| set.scene.push_layer());
            for (layer, is_shape) in [(base, true), (content, false)] {
                let within = Some(MaskPart { base, is_shape });
                let around = around.filter(|_| is_shape);
                let place = Rect::new(25.0, 25.0, 10.0, 10.0);
                set.scene[layer].quads.insert(place, QuadStyle::fill(color));
                set.scene.set_masking(layer, Masking { within, around });
            }
            let is_shape = false;
            around = Some(MaskPart { base, is_shape });
        }
        assert_eq!(set.colors([[11, 11], [27, 27]]), [GREEN, GREEN]);
        set.stage.set_native_view(5, None);
        assert_eq!(set.colors([[11, 11], [27, 27]]), [RED, GREEN]);
    }

    pub(crate) fn a_native_view_goes_where_its_layer_goes() {
        let mut set = Set::new();
        set.colors([]);
        set.scene[set.middle].set_offset([-8.0, 6.0]);
        let shown = set.colors([[11, 11], [3, 17], [21, 20], [23, 20]]);
        assert_eq!(shown, [RED, GREEN, GREEN, RED]);
        let place = Rect::new(20.0, 0.0, 10.0, 4.0);
        set.scene[set.middle].quads.set_rect(set.place, place);
        let shown = set.colors([[13, 7], [20, 9], [23, 7], [13, 11]]);
        assert_eq!(shown, [GREEN, GREEN, RED, RED], "in a smaller box");
    }

    pub(crate) fn a_native_view_is_cut_with_its_layer() {
        let mut set = Set::new();
        let clip = |x, y, w, h| Some(Rect::new(x, y, w, h).into());
        set.scene[set.middle].set_clip(clip(0.0, 0.0, 40.0, 15.0));
        assert_eq!(set.colors([[12, 14], [12, 16]]), [GREEN, RED]);
        set.scene[set.middle].set_clip(clip(15.0, 12.0, 20.0, 5.0));
        let shown = set.colors([[14, 14], [16, 14], [16, 18], [16, 11]]);
        assert_eq!(shown, [RED, GREEN, RED, RED]);
        set.scene[set.middle].set_offset([0.0, -4.0]);
        let shown = set.colors([[16, 13], [16, 16], [16, 11]]);
        assert_eq!(shown, [GREEN, GREEN, RED], "which its offset leaves alone");
        set.scene[set.middle].set_clip(clip(0.0, 0.0, 0.0, 0.0));
        assert_eq!(set.colors([[12, 14]]), [RED]);
        set.scene[set.middle].set_clip(None);
        assert_eq!(set.colors([[12, 14]]), [GREEN]);
    }

    pub(crate) fn a_native_view_is_cut_along_round_corners() {
        let mut set = Set::new();
        let card = Rect::new(12.0, 12.0, 16.0, 16.0);
        let round = Clip::rounded(card, Radii::all(8.0));
        set.scene[set.middle].set_clip(Some(round));
        let shown = set.colors([[13, 13], [20, 13], [20, 20], [26, 13], [11, 20]]);
        assert_eq!(shown, [RED, GREEN, GREEN, RED, RED]);
        let view = Clip::from(Rect::new(0.0, 15.0, 40.0, 25.0));
        set.scene[set.middle].set_clip(Some(round.within(&view)));
        let shown = set.colors([[12, 15], [20, 15], [20, 14], [20, 20]]);
        assert_eq!(shown, [RED, GREEN, RED, GREEN], "in part out of sight");
        set.scene[set.middle].set_clip(Some(card.into()));
        assert_eq!(set.colors([[12, 12], [11, 20]]), [GREEN, RED]);
    }

    pub(crate) fn a_native_view_fades_and_grows_with_its_layer() {
        let mut set = Set::new();
        set.scene[set.middle].set_opacity(0.5);
        let [Rgba([red, green, ..])] = set.colors([[12, 12]]);
        assert!(red.abs_diff(128) < 3 && green.abs_diff(128) < 3);
        set.scene[set.middle].set_opacity(0.0);
        assert_eq!(set.colors([[12, 12]]), [RED]);
        set.scene[set.middle].set_opacity(1.0);
        let twice = Transform::around([20.0, 20.0], 1.5, 0.0);
        set.scene[set.middle].set_transform(twice);
        assert_eq!(set.colors([[6, 6], [4, 6]]), [GREEN, RED]);
        set.scene[set.middle].set_transform(Transform::IDENTITY);
        assert_eq!(set.colors([[6, 6], [12, 12]]), [RED, GREEN]);
    }

    pub(crate) fn a_native_view_is_as_round_as_its_box() {
        let mut set = Set::new();
        let quads = &mut set.scene[set.middle].quads;
        quads.set_style(set.place, QuadStyle::default().radius(10.0));
        assert_eq!(set.colors([[11, 11], [20, 11]]), [RED, GREEN]);
        let quads = &mut set.scene[set.middle].quads;
        quads.set_style(set.place, QuadStyle::default());
        assert_eq!(set.colors([[11, 11]]), [GREEN]);
    }

    pub(crate) fn a_native_view_that_leaves_shows_what_was_under_it() {
        let mut set = Set::new();
        assert_eq!(set.colors([[12, 12]]), [GREEN]);
        assert!(set.stage.native_view(5).is_some());
        set.scene[set.middle].quads.remove(set.place);
        set.stage.set_native_view(5, None);
        assert_eq!(set.colors([[12, 12]]), [RED]);
        assert!(set.stage.native_view(5).is_none());
        set.stage.set_native_view(6, Some(NativeView::default()));
        assert!(set.stage.native_view(6).is_none(), "nothing to show");
    }

    fn material_view(set: &Set) -> Retained<NSView> {
        let mounted = set.stage.native_view(5).expect("a view");
        mounted
            .around()
            .subviews()
            .firstObject()
            .expect("one in it")
    }

    fn class_of(view: &NSView) -> &str {
        view.class().name().to_str().expect("a name")
    }

    fn has_glass() -> bool {
        AnyClass::get(c"NSGlassEffectView").is_some()
    }

    pub(crate) fn a_material_is_as_large_and_as_round_as_its_box() {
        for material in [Material::GLASS, Material::BAR] {
            let mut set = Set::new();
            let glass = Some(NativeView::of_material(material));
            set.stage.set_native_view(5, glass);
            let (layer, place) = (set.middle, set.place);
            let round = QuadStyle::default().radius(6.0);
            set.scene[layer].quads.set_style(place, round);
            set.tree.sync(&mut set.scene, 1.0);
            let view = material_view(&set);
            assert_eq!(view.frame().size, NSSize::new(20.0, 20.0));
            // SAFETY: both have a radius, the view that is glass or the layer of the other.
            let radius: f64 = unsafe {
                if class_of(&view) == "NSGlassEffectView" {
                    msg_send![&*view, cornerRadius]
                } else {
                    let layer: Retained<CALayer> = msg_send![&*view, layer];
                    assert!(layer.masksToBounds());
                    layer.cornerRadius()
                }
            };
            assert_eq!(radius, 6.0, "{material:?}");
        }
    }

    pub(crate) fn a_material_becomes_another_in_its_view_if_that_can_show_it() {
        let set = Set::new();
        let show = |material| {
            let view = Some(NativeView::of_material(material));
            set.stage.set_native_view(5, view);
            material_view(&set)
        };
        let glass = show(Material::GLASS);
        let green = show(Material::GLASS.tint(GREEN));
        assert_eq!(glass, green, "the same view");
        if has_glass() {
            // SAFETY: a glass view tells its tint, a color.
            let tint: Option<Retained<AnyObject>> = unsafe { msg_send![&*green, tintColor] };
            assert!(tint.is_some());
        }
        let bar = show(Material::BAR);
        assert_eq!(bar != green, has_glass(), "a blur is not glass");
        assert_eq!(class_of(&bar), "NSVisualEffectView");
        assert_eq!(bar.subviews().len(), 0);
        let green = show(Material::BAR.tint(GREEN));
        assert_eq!((green.clone(), green.subviews().len()), (bar.clone(), 1));
        assert_eq!(show(Material::THIN), bar);
        assert_ne!(show(Material::GLASS), bar);
    }

    fn group_around(set: &Set, number: u32) -> Option<Retained<NSView>> {
        let mounted = set.stage.native_view(number).expect("a view");
        // SAFETY: `NSView` has `superview`, and these are in a view that is kept.
        let superview = |view: &NSView| unsafe { view.superview() };
        let mut around = std::iter::successors(superview(mounted.around()), |view| superview(view));
        around.find(|view| class_of(view) == "NSGlassEffectContainerView")
    }

    pub(crate) fn glass_of_a_group_is_in_one_view_for_as_long_as_there_is_some() {
        let mut set = Set::new();
        let layer = set.scene.push_layer();
        let place = Rect::new(32.0, 10.0, 6.0, 20.0);
        let place = set.scene[layer].quads.insert(place, QuadStyle::default());
        set.scene[layer].set_native_view(Some((6, place)));
        let group = GlassGroup::new(8.0);
        let grouped = Material::GLASS.group(group);
        let mut show = |number: u32, material: Material| {
            let view = Some(NativeView::of_material(material));
            set.stage.set_native_view(number, view);
            set.tree.sync(&mut set.scene, 1.0);
            group_around(&set, number)
        };
        assert_eq!(show(5, Material::GLASS), None);
        assert_eq!(show(6, Material::BAR.group(group)), None, "a blur");
        let around = show(5, grouped);
        assert_eq!(around.is_some(), has_glass());
        assert_eq!(show(6, grouped), around);
        assert_eq!(show(6, grouped.tint(GREEN)), around);
        assert_eq!(show(5, Material::GLASS), None, "it left");
        assert_eq!(show(5, grouped), around, "and is back");
        if let Some(around) = &around {
            // SAFETY: it is an `NSGlassEffectContainerView`, which has a spacing.
            let spacing: f64 = unsafe { msg_send![&**around, spacing] };
            assert_eq!(spacing, 8.0);
        }
        for number in [5, 6] {
            set.stage.set_native_view(number, None);
        }
        // SAFETY: as above.
        let is_gone = around.is_none_or(|around| unsafe {
            let around = around.superview().expect("a view that has its place");
            around.superview().is_none()
        });
        assert!(is_gone, "nothing is in it");
    }
}
