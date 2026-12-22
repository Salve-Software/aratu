package dev.aratu;

import android.graphics.Rect;

/** Something on screen as a service reads it. The numbers are those of the shell. */
final class Item {
    static final int FACTS = 14;
    static final int HEADER = 1;
    static final int BUTTON = 2;
    static final int IMAGE = 3;
    static final int FIELD = 4;
    static final int SCROLLS = 5;
    /** The longest text the system's own views give a service. */
    static final int LONGEST = 100_000;

    final int number;
    final int role;
    final int marks;
    final int inside;
    final Rect frame;
    final int scrolled;
    final int extent;
    final int anchor;
    final int cursor;
    final int rows;
    final int index;
    final String label;
    final String value;

    Item(int at, int[] facts, String[] words) {
        int first = at * FACTS;
        number = facts[first];
        role = facts[first + 1];
        marks = facts[first + 2];
        inside = facts[first + 3];
        int corner = first + 4;
        frame = new Rect(
                facts[corner], facts[corner + 1], facts[corner + 2], facts[corner + 3]);
        scrolled = facts[first + 8];
        extent = facts[first + 9];
        anchor = facts[first + 10];
        cursor = facts[first + 11];
        rows = facts[first + 12];
        index = facts[first + 13];
        label = cut(words[at * 2]);
        value = cut(words[at * 2 + 1]);
    }

    private static String cut(String text) {
        if (text.length() <= LONGEST) {
            return text;
        }
        boolean splits = Character.isHighSurrogate(text.charAt(LONGEST - 1));
        return text.substring(0, splits ? LONGEST - 1 : LONGEST);
    }

    boolean isAcross() {
        return (marks & 1) != 0;
    }

    boolean isFocused() {
        return (marks & 2) != 0;
    }

    boolean isSecret() {
        return (marks & 4) != 0;
    }

    boolean hasLines() {
        return (marks & 8) != 0;
    }

    boolean isCheckable() {
        return (marks & 16) != 0;
    }

    boolean isChecked() {
        return (marks & 32) != 0;
    }

    boolean isOff() {
        return (marks & 64) != 0;
    }

    boolean isPicked() {
        return (marks & 128) != 0;
    }

    boolean steps() {
        return (marks & 256) != 0;
    }

    /** What a service steps through; a field's name is not in it. */
    String text() {
        return role == FIELD ? value : label;
    }

    String type() {
        if (steps()) {
            return "android.widget.SeekBar";
        }
        if (isCheckable()) {
            return "android.widget.Switch";
        }
        switch (role) {
            case BUTTON:
                return "android.widget.Button";
            case IMAGE:
                return "android.widget.ImageView";
            case FIELD:
                return "android.widget.EditText";
            case SCROLLS:
                return isAcross()
                        ? "android.widget.HorizontalScrollView"
                        : "android.widget.ScrollView";
            default:
                return "android.widget.TextView";
        }
    }
}
