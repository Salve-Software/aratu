//! How letters and lines look, in the colors of the theme.

use aratu_components::{icons, theme};
use aratu_text::{FontFamily, LineGround, LineLook, LineMark, Span, StyledLine, Weight};
use aratu_ui::{Rgba, light_dark};

use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};

const LEVEL: f32 = 1.7;
const QUOTE: f32 = 1.0;
const CODE: f32 = 0.7;
const SIZE_OF_CODE: f32 = 0.9;
const SIZE_OF_A_BOX: f32 = 1.25;
const DOTS: [&str; 3] = ["\u{2022}", "\u{25e6}", "\u{25aa}"];

const CODE_FONT: &FontFamily = &FontFamily::MONOSPACED;
const YELLOW: Rgba = Rgba::hex(0xffe98a);
const YELLOW_IN_THE_DARK: Rgba = Rgba::hex(0x6b5a12);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Colors {
    accent: Rgba,
    muted: Rgba,
    code: Rgba,
    bar: Rgba,
    highlight: Rgba,
}

impl Colors {
    pub(crate) fn now() -> Self {
        Self {
            accent: theme::accent(),
            muted: theme::muted_text(),
            code: theme::field(),
            bar: theme::border(),
            highlight: light_dark(YELLOW, YELLOW_IN_THE_DARK)(),
        }
    }
}

fn letters_of(style: &Style, colors: &Colors) -> Span {
    let is_link = style.link.is_some();
    let is_colored = is_link || style.stands_for.is_some();
    Span {
        weight: style.has(&Mark::Bold).then_some(Weight::BOLD),
        italic: style.has(&Mark::Italic).then_some(true),
        family: style.has(&Mark::Code).then_some(CODE_FONT),
        color: is_colored.then_some(colors.accent),
        underline: is_link || style.has(&Mark::Underline),
        strike: style.has(&Mark::Strike),
        icon: None,
        ground: match (style.has(&Mark::Highlight), style.has(&Mark::Code)) {
            (true, _) => Some(colors.highlight),
            (false, true) => Some(colors.code),
            (false, false) => None,
        },
    }
}

fn mark_of(line: &Line, number: Option<usize>, colors: &Colors) -> Option<LineMark> {
    let icon = |icon, color| LineMark {
        letters: "".into(),
        look: Span {
            icon: Some(icon),
            color: Some(color),
            ..Span::default()
        },
        scale: SIZE_OF_A_BOX,
        takes_taps: true,
    };
    let letters = |letters| LineMark {
        letters,
        look: Span {
            color: Some(colors.muted),
            ..Span::default()
        },
        scale: 1.0,
        takes_taps: false,
    };
    match line.kind {
        LineKind::Bullet => {
            let dot = DOTS[usize::from(line.level) % DOTS.len()];
            Some(letters(dot.into()))
        }
        LineKind::Number => Some(letters(format!("{}.", number.unwrap_or(1)).into())),
        LineKind::Check(false) => Some(icon(icons::CIRCLE, colors.muted)),
        LineKind::Check(true) => Some(icon(icons::CIRCLE_CHECK, colors.accent)),
        _ => None,
    }
}

fn above(line: &Line, last: Option<LineKind>) -> f32 {
    let goes_on = last.is_some_and(|last| last.is_like(line.kind));
    match line.kind {
        LineKind::Heading(1) => 0.9,
        LineKind::Heading(2) => 0.8,
        LineKind::Heading(_) => 0.6,
        LineKind::Check(_) => 0.45,
        LineKind::Bullet | LineKind::Number => 0.2,
        LineKind::Quote | LineKind::Code if goes_on => 0.0,
        LineKind::Quote => 0.4,
        LineKind::Code => 0.75,
        LineKind::Plain => match last {
            Some(LineKind::Quote) => 0.4,
            Some(LineKind::Code) => 0.75,
            Some(LineKind::Heading(_)) => 0.2,
            _ => 0.0,
        },
    }
}

pub(crate) fn look_of(
    line: &Line,
    last: Option<LineKind>,
    number: Option<usize>,
    colors: &Colors,
) -> LineLook {
    let is_heading = matches!(line.kind, LineKind::Heading(_));
    let is_code = line.kind == LineKind::Code;
    let is_pale = matches!(line.kind, LineKind::Quote | LineKind::Check(true));
    LineLook {
        scale: match line.kind {
            LineKind::Heading(1) => 1.75,
            LineKind::Heading(2) => 1.4,
            LineKind::Heading(3) => 1.2,
            LineKind::Code => SIZE_OF_CODE,
            _ => 1.0,
        },
        letters: Span {
            weight: is_heading.then_some(Weight::BOLD),
            family: is_code.then_some(CODE_FONT),
            color: is_pale.then_some(colors.muted),
            ..Span::default()
        },
        indent: match line.kind {
            LineKind::Quote => QUOTE,
            LineKind::Code => CODE,
            kind if kind.is_item() => LEVEL * f32::from(line.level + 1),
            _ => 0.0,
        },
        above: above(line, last),
        mark: mark_of(line, number, colors),
        ground: match line.kind {
            LineKind::Quote => Some(LineGround::Bar(colors.bar)),
            LineKind::Code => Some(LineGround::Box(colors.code)),
            _ => None,
        },
    }
}

pub(crate) fn styled(line: &Line, look: LineLook, colors: &Colors) -> StyledLine {
    let spans = line.runs();
    let spans = spans.map(|(run, style)| (run.end, letters_of(style, colors)));
    let spans: Vec<(usize, Span)> = spans.collect();
    let is_plain = spans.iter().all(|(_, span)| *span == Span::default());
    StyledLine {
        text: line.text.clone(),
        spans: if is_plain { Vec::new() } else { spans },
        look,
    }
}
