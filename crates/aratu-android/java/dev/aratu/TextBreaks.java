package dev.aratu;

import android.icu.text.BreakIterator;

import java.util.Arrays;
import java.util.Locale;

/** Finds where lines may break and words end, with dictionaries for languages without spaces. */
final class TextBreaks {
    private TextBreaks() {}

    static int[] find(String text, boolean ofWords) {
        BreakIterator iterator = ofWords
                ? BreakIterator.getWordInstance(Locale.ROOT)
                : BreakIterator.getLineInstance(Locale.ROOT);
        iterator.setText(text);
        int[] breaks = new int[text.length()];
        int count = 0;
        for (int at = iterator.next(); at != BreakIterator.DONE; at = iterator.next()) {
            breaks[count++] = at;
        }
        return Arrays.copyOf(breaks, count);
    }
}
