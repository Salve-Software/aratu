package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.util.function.Predicate;

/** Opens the safe of the `services` example with a code that the phone has only during the test. */
public final class OwnerTest extends ServicesTest {
    private static final String CODE = "1234";
    private static final String SAFE = "Number of the safe";
    private static final String NUMBER = "2580";
    private static final String ENTER = "com.android.systemui:id/key_enter";
    private static final long SLIDING_IN_MILLIS = 800;
    private static final long KEY_MILLIS = 150;
    private static final long LEAVING_MILLIS = 1_500;

    @Override
    protected void runTests() {
        readAllWindows();
        openApp();
        check("the phone lets anybody in", told().contains("This phone lets anybody in"));
        open(SAFE);
        waitFor("what is wrong", () -> findText("the phone has nothing to know its owner by"));
        shell("locksettings set-pin " + CODE);
        try {
            openWithCode();
        } finally {
            shell("locksettings clear --old " + CODE);
        }
    }

    private void openWithCode() {
        leaveAndComeBack();
        check("it asks for the code", told().contains("Asks for the code of the phone"));

        ask();
        goBack();
        waitFor("the app", () -> findFirst(node -> textOf(node).startsWith(SAFE)));
        check("who leaves sees nothing", !told().contains(NUMBER));

        ask();
        enterCode();
        waitFor("the number", () -> findFirst(node -> textOf(node).contains(NUMBER)));
        check("the owner sees the number", true);

        leaveAndComeBack();
        check("and nobody else after them", !told().contains(NUMBER));
    }

    private void ask() {
        open(SAFE);
        waitFor("the reason", () ->
                overTheApp(node -> textOf(node).equals("See the number of the safe")));
        SystemClock.sleep(SLIDING_IN_MILLIS);
    }

    // An older phone asks with a field, and the first step back is for its keyboard.
    private void goBack() {
        if (hasKeyboard()) {
            press(KeyEvent.KEYCODE_BACK);
            SystemClock.sleep(SLIDING_IN_MILLIS);
        }
        press(KeyEvent.KEYCODE_BACK);
    }

    private void enterCode() {
        if (hasKeyboard()) {
            CODE.chars().forEach(digit -> press(KeyEvent.KEYCODE_0 + digit - '0'));
            press(KeyEvent.KEYCODE_ENTER);
            return;
        }
        for (String digit : CODE.split("")) {
            tap(digit, node -> textOf(node).equals(digit));
        }
        tap("the key to go on", node -> ENTER.equals(node.getViewIdResourceName()));
    }

    private boolean hasKeyboard() {
        return ui.getWindows().stream()
                .anyMatch(window -> window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD);
    }

    private void tap(String key, Predicate<AccessibilityNodeInfo> predicate) {
        tap(boundsOf(waitFor(key, () -> overTheApp(predicate))));
        SystemClock.sleep(KEY_MILLIS);
    }

    private String told() {
        return textOf(reveal(SAFE));
    }

    private void leaveAndComeBack() {
        press(KeyEvent.KEYCODE_HOME);
        SystemClock.sleep(LEAVING_MILLIS);
        comeBackToApp();
        waitFor("the app", () -> findFirst(node -> true));
    }
}
