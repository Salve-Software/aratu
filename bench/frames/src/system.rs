//! Who gets the scene of a frame: nobody, or what draws it on one of the phones.

#[cfg(target_vendor = "apple")]
use aratu_metal::LayerTree;
use aratu_scene::Scene;
use aratu_ui::Headless;

use crate::painter::Painter;

pub(crate) const SCALE: f32 = 3.0;
pub(crate) const SIZE: [f32; 2] = [390.0, 844.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Nothing,
    Surfaces,
    #[cfg(target_vendor = "apple")]
    Layers,
}

pub(crate) enum Display {
    Nothing,
    Surfaces(Box<Painter>),
    #[cfg(target_vendor = "apple")]
    Layers(Box<LayerTree>),
}

impl System {
    pub(crate) fn all() -> Vec<Self> {
        vec![
            Self::Nothing,
            Self::Surfaces,
            #[cfg(target_vendor = "apple")]
            Self::Layers,
        ]
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|system| system.name() == name)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Surfaces => "surfaces",
            #[cfg(target_vendor = "apple")]
            Self::Layers => "layers",
        }
    }

    pub(crate) fn display(self) -> Display {
        match self {
            Self::Nothing => Display::Nothing,
            Self::Surfaces => Display::Surfaces(Box::default()),
            #[cfg(target_vendor = "apple")]
            Self::Layers => Display::Layers(Box::default()),
        }
    }
}

impl Display {
    pub(crate) fn show(&mut self, app: &mut Headless) {
        app.lend_scene(|scene: &mut Scene| match self {
            Self::Nothing => {}
            Self::Surfaces(painter) => painter.draw(scene),
            #[cfg(target_vendor = "apple")]
            Self::Layers(tree) => {
                tree.sync(scene, SCALE);
            }
        });
    }
}
