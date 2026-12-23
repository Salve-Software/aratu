package dev.aratu;

import android.icu.text.BreakIterator;

import java.util.Arrays;
import java.util.Locale;

/** Finds where a line may break, with a dictionary for languages written without spaces. */
final class LineBreaks {
    private static final BreakIterator LINES = BreakIterator.getLineInstance(Locale.ROOT);

    private LineBreaks() {}

    static synchronized int[] in(String line) {
        LINES.setText(line);
        int[] breaks = new int[line.length()];
        int count = 0;
        for (int at = LINES.next(); at != BreakIterator.DONE; at = LINES.next()) {
            breaks[count++] = at;
        }
        return Arrays.copyOf(breaks, count);
    }
}
