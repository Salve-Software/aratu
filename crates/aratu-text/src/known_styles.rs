//! What the last few styles came to, as most texts of a screen have one of a few.

use crate::row_box::RowBox;
use crate::style::TextStyle;
use crate::typesetter::Typesetter;

const KEPT: usize = 8;

#[derive(Clone, Copy)]
pub(crate) struct Settled {
    pub(crate) font_style: u16,
    pub(crate) tracking: f32,
    pub(crate) row_box: RowBox,
}

#[derive(Default)]
pub(crate) struct KnownStyles {
    all: Vec<(TextStyle, Settled)>,
    oldest: usize,
}

impl KnownStyles {
    pub(crate) fn find(&self, style: &TextStyle) -> Option<Settled> {
        let mut all = self.all.iter();
        let known = all.find(|(known, _)| are_set_alike(known, style));
        known.map(|(_, settled)| *settled)
    }

    fn keep(&mut self, style: &TextStyle, settled: Settled) {
        if self.all.len() < KEPT {
            self.all.push((*style, settled));
            return;
        }
        self.all[self.oldest] = (*style, settled);
        self.oldest = (self.oldest + 1) % KEPT;
    }
}

fn are_set_alike(one: &TextStyle, other: &TextStyle) -> bool {
    let family = |style: &TextStyle| style.family.map(std::ptr::from_ref);
    let looks = |style: &TextStyle| (style.weight, style.italic, style.tabular);
    let rows = |style: &TextStyle| (style.line_align, style.snaps_to_last_line);
    one.size == other.size
        && looks(one) == looks(other)
        && one.line_height == other.line_height
        && one.letter_spacing == other.letter_spacing
        && one.snaps_letters == other.snaps_letters
        && rows(one) == rows(other)
        && family(one) == family(other)
}

impl Typesetter {
    // For what decides which fonts and which rows a style has.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Self)) {
        change(self);
        self.known = KnownStyles::default();
    }

    pub(crate) fn settle(&mut self, style: &TextStyle) -> Settled {
        let known = self.known.find(style);
        known.unwrap_or_else(|| self.settle_anew(style))
    }

    #[inline(never)]
    fn settle_anew(&mut self, style: &TextStyle) -> Settled {
        let font_style = self.font_style(*style);
        let of_fonts = &self.styles[usize::from(font_style)];
        let own = self.fonts.tracking(of_fonts.fonts[0], style.size);
        let settled = Settled {
            font_style,
            tracking: own + style.letter_spacing_ems(),
            row_box: self.row_box_of(of_fonts.reach, style),
        };
        self.known.keep(style, settled);
        settled
    }
}
