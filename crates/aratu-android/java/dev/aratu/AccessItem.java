package dev.aratu;

import android.graphics.Rect;

/** An accessibility element, unpacked from what native code sends. */
final class AccessItem {
    static final int NUMBERS = 16;
    static final int TEXTS = 4;
    static final int NONE = -1;

    static final int HEADER = 1;
    static final int BUTTON = 2;
    static final int IMAGE = 3;
    static final int TEXT_FIELD = 4;
    static final int SCROLL = 5;
    static final int LINK = 6;
    static final int TAB = 7;
    static final int TAB_BAR = 8;

    private static final int HORIZONTAL = 1;
    private static final int FOCUSED = 1 << 1;
    private static final int PASSWORD = 1 << 2;
    private static final int MULTILINE = 1 << 3;
    private static final int CHECKABLE = 1 << 4;
    private static final int CHECKED = 1 << 5;
    private static final int DISABLED = 1 << 6;
    private static final int SELECTED = 1 << 7;
    private static final int ADJUSTABLE = 1 << 8;
    private static final int MIRRORED = 1 << 9;

    // The limit of the system's own views, below what one binder transaction can carry.
    private static final int MAX_TEXT_LENGTH = 100_000;

    final int id;
    final int role;
    final int parent;
    final Rect frame;
    final int scrollOffset;
    final int maxScrollOffset;
    final int selectionAnchor;
    final int selectionCursor;
    final int rowCount;
    final int columnCount;
    final int rowIndex;
    final int columnIndex;
    final String label;
    final String value;
    final String roleName;
    final String[] actions;
    private final int flags;

    AccessItem(int index, int[] numbers, String[] texts) {
        int at = index * NUMBERS;
        id = numbers[at];
        role = numbers[at + 1];
        flags = numbers[at + 2];
        parent = numbers[at + 3];
        frame = new Rect(numbers[at + 4], numbers[at + 5], numbers[at + 6], numbers[at + 7]);
        scrollOffset = numbers[at + 8];
        maxScrollOffset = numbers[at + 9];
        selectionAnchor = numbers[at + 10];
        selectionCursor = numbers[at + 11];
        rowCount = numbers[at + 12];
        columnCount = numbers[at + 13];
        rowIndex = numbers[at + 14];
        columnIndex = numbers[at + 15];
        label = truncate(texts[index * TEXTS]);
        value = truncate(texts[index * TEXTS + 1]);
        String names = texts[index * TEXTS + 2];
        actions = names.isEmpty() ? new String[0] : names.split("\n");
        roleName = texts[index * TEXTS + 3];
    }

    private static String truncate(String text) {
        if (text.length() <= MAX_TEXT_LENGTH) {
            return text;
        }
        boolean splitsPair = Character.isHighSurrogate(text.charAt(MAX_TEXT_LENGTH - 1));
        return text.substring(0, splitsPair ? MAX_TEXT_LENGTH - 1 : MAX_TEXT_LENGTH);
    }

    private boolean has(int flag) {
        return (flags & flag) != 0;
    }

    boolean isHorizontal() {
        return has(HORIZONTAL);
    }

    boolean isMirrored() {
        return has(MIRRORED);
    }

    boolean isFocused() {
        return has(FOCUSED);
    }

    boolean isPassword() {
        return has(PASSWORD);
    }

    boolean isMultiline() {
        return has(MULTILINE);
    }

    boolean isCheckable() {
        return has(CHECKABLE);
    }

    boolean isChecked() {
        return has(CHECKED);
    }

    boolean isEnabled() {
        return !has(DISABLED);
    }

    boolean isSelected() {
        return has(SELECTED);
    }

    boolean isAdjustable() {
        return has(ADJUSTABLE);
    }

    boolean takesTaps() {
        return role == BUTTON || role == LINK || role == TAB;
    }

    String text() {
        return role == TEXT_FIELD ? value : label;
    }

    String className() {
        if (isAdjustable()) {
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
            case TEXT_FIELD:
                return "android.widget.EditText";
            case LINK:
            case TAB:
                return "android.view.View";
            case TAB_BAR:
                return "android.view.ViewGroup";
            case SCROLL:
                return isHorizontal()
                        ? "android.widget.HorizontalScrollView"
                        : "android.widget.ScrollView";
            default:
                return "android.widget.TextView";
        }
    }
}
