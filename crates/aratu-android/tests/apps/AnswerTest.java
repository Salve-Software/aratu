package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Chooses a note of the `notes` example for the activity of another app, which asks for one. */
public final class AnswerTest extends AppTest {
    public AnswerTest() {
        super("dev.aratu.hosted");
    }

    @Override
    protected void runTests() {
        String title = "Tides " + SystemClock.uptimeMillis();
        openApp();
        waitFor("a button for a note", () -> findText("New note"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        write(waitFor("its title", () -> findFirst(node ->
                node.isEditable() && textOf(node).equals("Title"))), title);
        waitFor("what was written", () -> findText(title));
        press(KeyEvent.KEYCODE_BACK);
        waitFor("the row of the note", () -> findFirst(node ->
                node.isClickable() && !node.isEditable() && textOf(node).startsWith(title)))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the answer", () -> findText("Host " + title));
        check("the activity gets the note that was chosen", true);
        check("and the app stays until the activity closes it", findText("New note") != null);
    }
}
