//! Where the top of a sheet is for a height. Below its whole height it floats: it is smaller, and as
//! far from the bottom of the window as from the sides.

#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub(super) margin: f32,
    pub(super) shrinks_by: f32,
    pub(super) attaches_between: Option<[f32; 2]>,
}

impl Shape {
    pub(super) fn wholeness(&self, height: f32) -> f32 {
        let Some([below, whole]) = self.attaches_between else {
            return 0.0;
        };
        if whole <= below {
            return 1.0;
        }
        ((height - below) / (whole - below)).clamp(0.0, 1.0)
    }

    pub(super) fn scale(&self, height: f32) -> f32 {
        1.0 - self.shrinks_by * (1.0 - self.wholeness(height))
    }

    // How far its top is over the bottom of the window.
    pub(super) fn reach(&self, height: f32) -> f32 {
        let margin = self.margin * (1.0 - self.wholeness(height));
        margin + height * self.scale(height)
    }

    pub(super) fn height_for(&self, reach: f32) -> f32 {
        let floating = (reach - self.margin) / (1.0 - self.shrinks_by);
        let Some([below, whole]) = self.attaches_between else {
            return floating;
        };
        if whole <= below || reach >= whole {
            return reach;
        }
        if floating <= below {
            return floating;
        }
        let way = whole - below;
        let bend = way * self.shrinks_by;
        let rise = way * (1.0 - self.shrinks_by) + below * self.shrinks_by - self.margin;
        let left = reach - self.reach(below);
        let part = 2.0 * left / (rise + (rise * rise + 4.0 * bend * left).max(0.0).sqrt());
        below + part * way
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_height_of_each_reach_is_the_one_that_has_it() {
        let ways = [None, Some([400.0, 800.0]), Some([800.0, 800.0])];
        for (margin, shrinks_by) in [(0.0, 0.0), (8.0, 0.04), (40.0, 0.2)] {
            for attaches_between in ways {
                let shape = Shape {
                    margin,
                    shrinks_by,
                    attaches_between,
                };
                for height in (50..=800).step_by(25) {
                    let height = height as f32;
                    let found = shape.height_for(shape.reach(height));
                    assert!(
                        (found - height).abs() < 0.01,
                        "{shape:?}: {found} for {height}"
                    );
                }
            }
        }
    }
}
