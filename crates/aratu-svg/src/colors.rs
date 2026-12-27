//! The colors of CSS: hexadecimal digits, functions and names.

use aratu_vector::numbers::leading_number;

use super::values::{parse_fraction, parse_length};

const NAMED_COLORS: &str = "\
    aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff \
    beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 \
    brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e \
    coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff \
    darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 \
    darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 \
    darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b \
    darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 \
    deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff \
    firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc \
    ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f \
    grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082 ivory fffff0 \
    khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd \
    lightblue add8e6 lightcoral f08080 lightcyan e0ffff lightgoldenrodyellow fafad2 \
    lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a \
    lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 \
    lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 \
    magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 \
    mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a \
    mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 mintcream f5fffa \
    mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 \
    olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa \
    palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 \
    peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 \
    rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 \
    salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 \
    skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa \
    springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 \
    turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 \
    yellowgreen 9acd32";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CssColor {
    pub channels: [u8; 3],
    pub alpha: f32,
}

pub(super) fn parse_color(value: &str) -> Option<CssColor> {
    if let Some(digits) = value.strip_prefix('#') {
        return parse_digits(digits);
    }
    if let Some((function, arguments)) = value.split_once('(') {
        return parse_function(function, arguments.trim_end_matches(')'));
    }
    let mut words = NAMED_COLORS.split(' ');
    while let (Some(name), Some(digits)) = (words.next(), words.next()) {
        if value.eq_ignore_ascii_case(name) {
            return parse_digits(digits);
        }
    }
    None
}

fn parse_digits(digits: &str) -> Option<CssColor> {
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [red, green, blue, alpha] = match digits.len() {
        3 => double_digits(number << 4 | 0xf),
        4 => double_digits(number),
        6 => (number << 8 | 0xff).to_be_bytes(),
        8 => number.to_be_bytes(),
        _ => return None,
    };
    Some(CssColor {
        channels: [red, green, blue],
        alpha: f32::from(alpha) / 255.0,
    })
}

fn double_digits(number: u32) -> [u8; 4] {
    [12, 8, 4, 0].map(|shift| (number >> shift & 0xf) as u8 * 17)
}

fn parse_function(function: &str, arguments: &str) -> Option<CssColor> {
    let mut parts = arguments.split([',', ' ', '/']);
    let mut next = || parts.find(|part| !part.is_empty());
    let [one, two, three] = [next()?, next()?, next()?];
    let alpha = next().map_or(Some(1.0), parse_fraction)?;
    let channels = match function {
        "rgb" | "rgba" => {
            let channel = |part| parse_length(part, 255.0);
            [channel(one)?, channel(two)?, channel(three)?]
        }
        "hsl" | "hsla" => {
            let color = [
                leading_number(one)?,
                parse_fraction(two)?,
                parse_fraction(three)?,
            ];
            hsl_to_rgb(color).map(|channel| channel * 255.0)
        }
        _ => return None,
    };
    Some(CssColor {
        channels: channels.map(|channel| (channel + 0.5) as u8),
        alpha: alpha.clamp(0.0, 1.0),
    })
}

fn hsl_to_rgb([hue, saturation, lightness]: [f32; 3]) -> [f32; 3] {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|turn| {
        let at = (turn + hue / 30.0).rem_euclid(12.0);
        lightness - reach * (at - 3.0).min(9.0 - at).clamp(-1.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_written_in_many_ways() {
        for (written, channels, alpha) in [
            ("#1af", [0x11, 0xaa, 0xff], 1.0),
            ("#1af3", [0x11, 0xaa, 0xff], 0.2),
            ("#102030", [16, 32, 48], 1.0),
            ("#10203033", [16, 32, 48], 0.2),
            ("rgb(1, 2,3)", [1, 2, 3], 1.0),
            ("rgb(100% 0% 40%)", [255, 0, 102], 1.0),
            ("rgba(1,2,300, .5)", [1, 2, 255], 0.5),
            ("rgb(1 2 3 / 50%)", [1, 2, 3], 0.5),
            ("hsl(0, 100%, 50%)", [255, 0, 0], 1.0),
            ("hsl(480deg 100% 25%)", [0, 128, 0], 1.0),
            ("hsla(200, 60%, 40%, .5)", [41, 122, 163], 0.5),
            ("Teal", [0, 128, 128], 1.0),
            ("aliceblue", [240, 248, 255], 1.0),
            ("yellowgreen", [154, 205, 50], 1.0),
        ] {
            let color = CssColor { channels, alpha };
            assert_eq!(parse_color(written), Some(color), "{written}");
        }
        for none in [
            "",
            "#12",
            "#zzz",
            "rgb(1,2)",
            "lab(1 2 3)",
            "no color",
            "ff0000",
            "alice",
        ] {
            assert_eq!(parse_color(none), None, "{none:?}");
        }
    }
}
