package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.List;

/** Writes in the fields of the `form` example with the keys of a keyboard. */
public final class KeysTest extends AppTest {
    public KeysTest() {
        super("dev.aratu.form");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the fields", () -> fields().size() == 2 ? fields().get(0) : null);
        fields().get(0).performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the focus", () -> fields().get(0).isFocused() ? fields().get(0) : null);
        press(KeyEvent.KEYCODE_MOVE_END, 0);
        while (!textOf(fields().get(0)).isEmpty() && !fields().get(0).isShowingHintText()) {
            press(KeyEvent.KEYCODE_DEL, 0);
        }

        type("crab");
        expect("letters are written", "crab");
        press(KeyEvent.KEYCODE_DPAD_LEFT, 0);
        press(KeyEvent.KEYCODE_DPAD_LEFT, 0);
        type("X");
        expect("they go where the arrows lead", "crXab");
        press(KeyEvent.KEYCODE_DEL, 0);
        press(KeyEvent.KEYCODE_MOVE_HOME, 0);
        press(KeyEvent.KEYCODE_FORWARD_DEL, 0);
        expect("keys erase to both sides", "rab");
        press(KeyEvent.KEYCODE_MOVE_END, 0);
        press(KeyEvent.KEYCODE_E, KeyEvent.META_ALT_ON | KeyEvent.META_ALT_LEFT_ON);
        type("ab");
        expect("an accent goes on the next letter alone", "rab\u00e1b");
        press(KeyEvent.KEYCODE_ENTER, 0);
        waitFor("the next field", () -> fields().get(1).isFocused() ? fields().get(1) : null);
        check("the key that submits a field goes to the next one", true);
    }

    private List<AccessibilityNodeInfo> fields() {
        return findAll(AccessibilityNodeInfo::isEditable);
    }

    private void type(String text) {
        KeyCharacterMap keys = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD);
        for (KeyEvent event : keys.getEvents(text.toCharArray())) {
            ui.injectInputEvent(event, true);
        }
    }

    private void press(int code, int meta) {
        long now = SystemClock.uptimeMillis();
        for (int action : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            ui.injectInputEvent(new KeyEvent(now, now, action, code, 0, meta), true);
        }
    }

    private void expect(String what, String text) {
        waitFor(what, () -> textOf(fields().get(0)).equals(text) ? fields().get(0) : null);
        check(what, true);
    }
}
