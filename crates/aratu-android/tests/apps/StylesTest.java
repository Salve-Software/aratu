package dev.aratu.tests;

import android.os.Bundle;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Writes a note with styles in the `notes` example, with the keys and the menu of the system. */
public final class StylesTest extends AppTest {
    private static final int CONTROL = KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON;

    public StylesTest() {
        super("dev.aratu.notes");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        openApp();
        waitFor("a button for a note", () -> findText("New note"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the page of the note", () -> findText("Delete note"));
        check("its page comes to rest", becomesIdle(SETTLING_MILLIS));
        note().performAction(AccessibilityNodeInfo.ACTION_FOCUS);
        waitFor("the focus", () -> note().isFocused() ? note() : null);

        type("Tide");
        expect("letters are written", "Tide");
        press(KeyEvent.KEYCODE_A, CONTROL);
        press(KeyEvent.KEYCODE_B, CONTROL);
        expectOn("a key makes them bold", "Bold", true);
        press(KeyEvent.KEYCODE_C, CONTROL);
        press(KeyEvent.KEYCODE_MOVE_END);
        press(KeyEvent.KEYCODE_ENTER);
        press(KeyEvent.KEYCODE_B, CONTROL);
        expectOn("what comes next is not", "Bold", false);
        press(KeyEvent.KEYCODE_V, CONTROL);
        expect("keys copy and paste", "Tide\nTide");
        expectOn("with the style", "Bold", true);

        select(5, 9);
        check("the menu cuts", note().performAction(AccessibilityNodeInfo.ACTION_CUT));
        expect("what is cut is gone", "Tide\n");
        check("the menu pastes", note().performAction(AccessibilityNodeInfo.ACTION_PASTE));
        expect("it comes back", "Tide\nTide");
        expectOn("with the style too", "Bold", true);
        press(KeyEvent.KEYCODE_Z, CONTROL);
        expect("a key takes it back", "Tide\n");
        press(KeyEvent.KEYCODE_Z, CONTROL | KeyEvent.META_SHIFT_ON);
        expect("and another does it again", "Tide\nTide");
        expectOn("in its style", "Bold", true);
        press(KeyEvent.KEYCODE_Z, CONTROL);
        press(KeyEvent.KEYCODE_Y, CONTROL);
        expect("as a third one does", "Tide\nTide");

        select(0, 0);
        type("# ");
        expectOn("a sign and a blank make a heading", "Heading", true);
        press(KeyEvent.KEYCODE_DEL);
        expectOn("which is none after Delete at its start", "Heading", false);
        expect("and no letter is lost", "Tide\nTide");

        select(9, 9);
        press(KeyEvent.KEYCODE_ENTER);
        type("[] ");
        type("Map");
        AccessibilityNodeInfo box = waitFor("the box of a line", () -> boxOf("Map", false));
        check("a service checks it", box.performAction(AccessibilityNodeInfo.ACTION_CLICK));
        waitFor("a box that is checked", () -> boxOf("Map", true));
    }

    private AccessibilityNodeInfo boxOf(String line, boolean isChecked) {
        return findFirst(node -> node.isCheckable() && node.isChecked() == isChecked
                && textOf(node).equals(line));
    }

    private AccessibilityNodeInfo note() {
        return findFirst(node -> node.isEditable() && !textOf(node).equals("Title"));
    }

    private void type(String text) {
        KeyCharacterMap keys = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD);
        for (KeyEvent event : keys.getEvents(text.toCharArray())) {
            ui.injectInputEvent(event, true);
        }
    }

    private void select(int start, int end) {
        Bundle selection = new Bundle();
        selection.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, start);
        selection.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, end);
        check("a service selects from " + start + " to " + end,
                note().performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, selection));
        waitFor("what is selected", () -> note().getTextSelectionStart() == start
                && note().getTextSelectionEnd() == end ? note() : null);
    }

    private void expect(String what, String text) {
        waitFor(what, () -> textOf(note()).equals(text) ? note() : null);
        check(what, true);
    }

    private void expectOn(String what, String button, boolean isOn) {
        waitFor(what, () -> {
            AccessibilityNodeInfo found = findText(button);
            return found != null && found.isSelected() == isOn ? found : null;
        });
        check(what, true);
    }
}
