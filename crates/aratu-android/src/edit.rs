use std::ops::Range;

/// What a text field holds: its text, its selection from `anchor` to `cursor`, and the part an
/// input method is still composing, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    pub anchor: usize,
    pub cursor: usize,
    pub composing: Option<Range<usize>>,
}

impl Edit {
    /// From Java, whose offsets are in UTF-16 units; one inside a character counts as its end.
    pub fn from_utf16(
        text: String,
        [anchor, cursor]: [i32; 2],
        composing: Option<[i32; 2]>,
    ) -> Self {
        let bytes = |units: i32| {
            let mut seen = 0;
            for (at, character) in text.char_indices() {
                if seen >= units {
                    return at;
                }
                seen += character.len_utf16() as i32;
            }
            text.len()
        };
        let (anchor, cursor) = (bytes(anchor), bytes(cursor));
        let composing = composing
            .map(|[from, to]| bytes(from.min(to))..bytes(from.max(to)))
            .filter(|range| !range.is_empty());
        Self {
            text,
            anchor,
            cursor,
            composing,
        }
    }

    /// The anchor and the cursor in the UTF-16 units Java counts.
    pub fn selection_in_utf16(&self) -> [i32; 2] {
        [self.anchor, self.cursor].map(|at| {
            let end = (0..=at.min(self.text.len()))
                .rev()
                .find(|at| self.text.is_char_boundary(*at))
                .unwrap_or(0);
            self.text[..end].encode_utf16().count() as i32
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_from_java_land_on_bytes() {
        let edit = Edit::from_utf16("a\u{e9}\u{1f980}b".to_owned(), [1, 4], Some([4, 2]));
        assert_eq!((edit.anchor, edit.cursor), (1, 7));
        assert_eq!(edit.composing, Some(3..7));
        assert_eq!(edit.selection_in_utf16(), [1, 4]);
    }

    #[test]
    fn an_offset_inside_a_pair_or_past_the_end_is_kept_in_the_text() {
        let edit = Edit::from_utf16("\u{1f980}".to_owned(), [1, 9], None);
        assert_eq!((edit.anchor, edit.cursor), (4, 4));
        assert_eq!(edit.composing, None);
        assert_eq!(edit.selection_in_utf16(), [2, 2]);
    }

    #[test]
    fn nothing_composed_is_no_range() {
        assert_eq!(
            Edit::from_utf16("abc".to_owned(), [3, 3], Some([2, 2])).composing,
            None
        );
    }
}
