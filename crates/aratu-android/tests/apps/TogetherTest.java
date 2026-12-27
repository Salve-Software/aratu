package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Opens the `notes` example twice, one over the other, as two screens of an app that share a thread. */
public final class TogetherTest extends NotesTest {
    public TogetherTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        String title = "Boats " + SystemClock.uptimeMillis();
        openApp();
        waitFor("the button", () -> findText("Host 0"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("a tap on it", () -> findText("Host 1"))
                .performAction(AccessibilityNodeInfo.ACTION_LONG_CLICK);
        waitFor("another screen", () -> findText("Host 0"));
        writeNote(title);
        check("a second screen works over the first", true);
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the first screen", () -> findText("Host 1"));
        rowOf(title);
        check("the first has what was written in the second", true);
        writeNote("More " + title);
        check("and goes on", true);
    }
}
