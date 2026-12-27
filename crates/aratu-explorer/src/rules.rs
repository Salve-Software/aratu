//! What can be wrong with a screen, each in a file of its own.

mod bars;
mod blank;
mod contrast;
mod cut;
mod fit;
mod margins;
mod names;
mod overlap;
mod reach;
mod size;
mod still;

use aratu_ui::Image;

use crate::finding::Finding;
use crate::screen::Screen;

pub(crate) fn judge(screen: &Screen, picture: Option<&Image>) -> Vec<Finding> {
    let mut findings = Vec::new();
    cut::judge(screen, &mut findings);
    fit::judge(screen, &mut findings);
    overlap::judge(screen, &mut findings);
    reach::judge(screen, &mut findings);
    bars::judge(screen, &mut findings);
    blank::judge(screen, &mut findings);
    size::judge(screen, &mut findings);
    names::judge(screen, &mut findings);
    margins::judge(screen, picture, &mut findings);
    still::judge(screen, &mut findings);
    if let Some(picture) = picture {
        contrast::judge(screen, picture, &mut findings);
    }
    findings
}
