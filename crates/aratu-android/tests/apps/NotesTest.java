package dev.aratu.tests;

import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/** Drives the `notes` example, which another app opens to choose a note. */
abstract class NotesTest extends AppTest {
    protected NotesTest(String app) {
        super(app);
    }

    protected void writeNote(String title) {
        waitFor("a button for a note", () -> findText("New note"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        write(waitFor("its title", () -> findFirst(node ->
                node.isEditable() && textOf(node).equals("Title"))), title);
        waitFor("what was written", () -> findText(title));
        press(KeyEvent.KEYCODE_BACK);
        rowOf(title);
    }

    protected void choose(String title) {
        rowOf(title).performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    protected AccessibilityNodeInfo rowOf(String title) {
        return waitFor("the row of " + title, () -> findFirst(node ->
                node.isClickable() && !node.isEditable() && textOf(node).startsWith(title)));
    }
}
