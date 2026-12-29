//! The fonts and the shaped words that all of the texts share.

use aratu_fonts::FontFamily;
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::{FontRequest, Fonts};
use crate::known_styles::KnownStyles;
use crate::lines::optimal::Break;
use crate::lines::shaped_row::ShapedRow;
use crate::paragraph::Content;
use crate::pixel_grid::PixelGrid;
use crate::row_box::Reach;
use crate::style::{FontStyle, TextStyle};
use crate::words::{Shaper, StyleRun, WordCache};

#[cfg(test)]
thread_local! {
    pub(crate) static SHAPERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) struct Typesetter {
    pub(crate) family: Option<&'static FontFamily>,
    pub(crate) fonts: Fonts,
    pub(crate) styles: Vec<FontStyle>,
    pub(crate) known: KnownStyles,
    pub(crate) words: WordCache,
    pub(crate) scale: f32,
    breaks: Vec<Break>,
    row: ShapedRow,
}

impl Typesetter {
    pub(crate) fn new() -> Self {
        Self {
            family: None,
            fonts: Fonts::new(),
            styles: Vec::new(),
            known: KnownStyles::default(),
            words: WordCache::default(),
            scale: 1.0,
            breaks: Vec::new(),
            row: ShapedRow::default(),
        }
    }

    pub(crate) fn choose_fonts(&mut self, content: &mut Content) {
        let (style, is_mirrored) = (content.style, content.is_mirrored);
        let settled = self.settle(&style);
        (content.font_style, content.tracking) = (settled.font_style, settled.tracking);
        content.style_runs.clear();
        if let Some(icon) = content.icon {
            content.style_runs.make().push(StyleRun {
                end: content.text.len(),
                style: content.font_style,
                icon: Some(self.fonts.icon_glyph(icon, style.weight, is_mirrored)),
            });
        }
        for (end, span) in content.spans.iter() {
            let own = span.apply_to(style);
            let icon = span
                .icon
                .map(|icon| self.fonts.icon_glyph(icon, own.weight, is_mirrored));
            let next = StyleRun {
                end: *end,
                style: self.font_style(own),
                icon,
            };
            let continues = |last: &&mut StyleRun| {
                last.style == next.style && last.icon.is_none() && next.icon.is_none()
            };
            let runs = content.style_runs.make();
            match runs.last_mut().filter(continues) {
                Some(last) => last.end = next.end,
                None => runs.push(next),
            }
        }
    }

    pub(crate) fn first_font(&self, content: &Content) -> u16 {
        self.styles[usize::from(content.font_style)].fonts[0]
    }

    pub(crate) fn font_style(&mut self, style: TextStyle) -> u16 {
        let family = style.family.or(self.family);
        let style = TextStyle { family, ..style };
        let request = FontRequest {
            weight: self.fonts.weight_of(style.weight).0,
            italic: style.italic,
            size: (self.fonts).optical_size(family, style.italic, style.size),
        };
        let is_spaced = style.letter_spacing != 0.0;
        let is_same = |known: &FontStyle| {
            let same = (known.request, known.is_spaced, known.is_tabular)
                == (request, is_spaced, style.tabular);
            same && known.snaps_letters == style.snaps_letters && known.family == family
        };
        let known = self.styles.iter().position(is_same);
        let index = known.unwrap_or_else(|| {
            let own = family.and_then(|family| self.fonts.family_font(family, request));
            let mut fonts: Vec<u16> = own.into_iter().collect();
            fonts.push(self.fonts.interface_font(request));
            fonts.extend(self.fonts.known_fallbacks(request));
            let reach = self.fonts.instance(fonts[0]).reach;
            (self.styles).push(FontStyle::new(style, request, fonts, reach));
            self.styles.len() - 1
        });
        assert!(index < 1 << 15, "fewer than 32,768 font styles");
        index as u16
    }

    pub(crate) fn load_fallbacks(&mut self, content: &Content) {
        let mut from = 0;
        for run in content.style_runs.iter() {
            self.load_fallbacks_for(&content.text[from..run.end], run.style);
            from = run.end;
        }
        if content.style_runs.is_empty() {
            self.load_fallbacks_for(&content.text, content.font_style);
        }
        self.words.forget_incomplete();
    }

    fn load_fallbacks_for(&mut self, text: &str, style_index: u16) {
        let style = &mut self.styles[usize::from(style_index)];
        let mut missing: Vec<&str> = Vec::new();
        for letter in text.graphemes(true) {
            let lacks = || self.fonts.font_for(&style.fonts, letter).is_none();
            if !missing.contains(&letter) && lacks() {
                missing.push(letter);
            }
        }
        (self.fonts).find_fallbacks(&missing, text, style.request, &mut style.fonts);
    }

    pub(crate) fn shaper<'a>(
        &'a mut self,
        content: &'a Content,
    ) -> (Shaper<'a>, &'a mut ShapedRow) {
        #[cfg(test)]
        SHAPERS.set(SHAPERS.get() + 1);
        let style = &content.style;
        let shaper = Shaper {
            text: &content.text,
            tracking: content.tracking,
            fonts: &mut self.fonts,
            words: &mut self.words,
            styles: &self.styles,
            style_runs: &content.style_runs,
            base_style: content.font_style,
            style_index: content.font_style,
            size: style.size,
            grid: PixelGrid::new(style.size, self.scale, style.snaps_letters),
            letter_spacing: style.letter_spacing_ems(),
            space: None,
            breaks: &mut self.breaks,
            misses_glyphs: false,
            reach_of_fallbacks: Reach::default(),
        };
        (shaper, &mut self.row)
    }
}
