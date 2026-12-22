package dev.aratu;

import android.view.accessibility.AccessibilityNodeInfo;

import java.text.BreakIterator;

/** Finds characters, words and paragraphs in a text, and compares two versions of one. */
final class TextUnits {
    private TextUnits() {}

    static int[] next(String text, int granularity, int from, boolean forward) {
        if (granularity == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH) {
            return nextParagraph(text, from, forward);
        }
        boolean byWord = granularity == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
        BreakIterator boundaries = byWord
                ? BreakIterator.getWordInstance()
                : BreakIterator.getCharacterInstance();
        boundaries.setText(text);
        int near = from;
        while (near != (forward ? text.length() : 0)) {
            int far = forward ? boundaries.following(near) : boundaries.preceding(near);
            int start = Math.min(near, far);
            int end = Math.max(near, far);
            if (!byWord || isWord(text, start, end)) {
                return new int[] {start, end};
            }
            near = far;
        }
        return null;
    }

    private static boolean isWord(String text, int start, int end) {
        return text.substring(start, end).codePoints().anyMatch(Character::isLetterOrDigit);
    }

    private static int[] nextParagraph(String text, int from, boolean forward) {
        int near = from;
        if (forward) {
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

    static int commonPrefix(String one, String other) {
        int limit = Math.min(one.length(), other.length());
        int length = 0;
        while (length < limit && one.charAt(length) == other.charAt(length)) {
            length++;
        }
        return length;
    }

    static int commonSuffix(String one, String other, int prefix) {
        int limit = Math.min(one.length(), other.length()) - prefix;
        int length = 0;
        while (length < limit
                && one.charAt(one.length() - 1 - length)
                        == other.charAt(other.length() - 1 - length)) {
            length++;
        }
        return length;
    }
}
