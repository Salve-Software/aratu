package dev.aratu.tests;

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
        readAllWindows();
        openForm();
        check("a field takes the focus from a service",
                fields().get(0).performAction(AccessibilityNodeInfo.ACTION_FOCUS));
        waitFor("the focus", () -> fields().get(0).isFocused() ? fields().get(0) : null);
        press(KeyEvent.KEYCODE_MOVE_END);
        while (!textOf(fields().get(0)).isEmpty() && !fields().get(0).isShowingHintText()) {
            press(KeyEvent.KEYCODE_DEL);
        }

        type("crab");
        expect("letters are written", "crab");
        press(KeyEvent.KEYCODE_DPAD_LEFT);
        press(KeyEvent.KEYCODE_DPAD_LEFT);
        type("X");
        expect("they go where the arrows lead", "crXab");
        press(KeyEvent.KEYCODE_DEL);
        press(KeyEvent.KEYCODE_MOVE_HOME);
        press(KeyEvent.KEYCODE_FORWARD_DEL);
        expect("keys erase to both sides", "rab");
        press(KeyEvent.KEYCODE_MOVE_END);
        press(KeyEvent.KEYCODE_E, KeyEvent.META_ALT_ON | KeyEvent.META_ALT_LEFT_ON);
        type("ab");
        expect("an accent goes on the next letter alone", "rab\u00e1b");
        press(KeyEvent.KEYCODE_A, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON);
        press(KeyEvent.KEYCODE_X, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON);
        waitFor("nothing", () -> fields().get(0).isShowingHintText() ? fields().get(0) : null);
        type("Is ");
        press(KeyEvent.KEYCODE_V, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON);
        expect("what a key cuts another one pastes", "Is rab\u00e1b");
        press(KeyEvent.KEYCODE_Z, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON);
        expect("a third takes it back", "Is ");
        press(KeyEvent.KEYCODE_Z, KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON | KeyEvent.META_SHIFT_ON);
        expect("and with shift it comes again", "Is rab\u00e1b");
        press(KeyEvent.KEYCODE_ENTER);
        waitFor("the next field", () -> fields().get(1).isFocused() ? fields().get(1) : null);
        check("the key that submits a field goes to the next one", true);
        fields().get(1).performAction(AccessibilityNodeInfo.ACTION_CLEAR_FOCUS);
        waitFor("no focus", () -> fields().get(1).isFocused() ? null : fields().get(1));
        waitFor("no keyboard", () -> keyboard() == null ? fields().get(1) : null);
        check("a service may take the focus away", true);

        openForm();
        check("an app that opens after a key shows no keyboard", keyboard() == null);
    }

    private void openForm() {
        openApp();
        waitFor("the fields", () -> fields().size() == 2 ? fields().get(0) : null);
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

    private void expect(String what, String text) {
        waitFor(what, () -> textOf(fields().get(0)).equals(text) ? fields().get(0) : null);
        check(what, true);
    }
}
