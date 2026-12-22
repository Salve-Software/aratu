package dev.aratu;

import android.view.accessibility.AccessibilityNodeInfo;

import java.text.BreakIterator;

/** The characters, words and paragraphs a service goes over a text by. */
final class TextUnits {
    private TextUnits() {}

    /** The nearest character, word or paragraph of a text after a place in it, or before. */
    static int[] next(String text, int unit, int from, boolean on) {
        if (unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH) {
            return paragraph(text, from, on);
        }
        boolean words = unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
        BreakIterator breaks = words
                ? BreakIterator.getWordInstance()
                : BreakIterator.getCharacterInstance();
        breaks.setText(text);
        int near = from;
        while (near != (on ? text.length() : 0)) {
            int far = on ? breaks.following(near) : breaks.preceding(near);
            int start = Math.min(near, far);
            int end = Math.max(near, far);
            if (!words || isWord(text, start, end)) {
                return new int[] {start, end};
            }
            near = far;
        }
        return null;
    }

    private static boolean isWord(String text, int start, int end) {
        return text.substring(start, end).codePoints().anyMatch(Character::isLetterOrDigit);
    }

    private static int[] paragraph(String text, int from, boolean on) {
        int near = from;
        if (on) {
            while (near < text.length() && text.charAt(near) == '\n') {
                near++;
            }
            int end = text.indexOf('\n', near);
            return near == text.length() ? null
                    : new int[] {near, end < 0 ? text.length() : end};
        }
        while (near > 0 && text.charAt(near - 1) == '\n') {
            near--;
        }
        return near == 0 ? null : new int[] {text.lastIndexOf('\n', near - 1) + 1, near};
    }
}
