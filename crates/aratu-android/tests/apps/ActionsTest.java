package dev.aratu.tests;

import android.os.Bundle;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;

/** Deletes a note of the `notes` example with the action that a screen reader has for its row. */
public final class ActionsTest extends AppTest {
    private final String title = "Tides " + SystemClock.uptimeMillis();

    public ActionsTest() {
        super("dev.aratu.notes");
    }

    @Override
    protected void runTests() {
        openApp();
        click(waitFor("the button for a note", () -> findText("New note")));
        AccessibilityNodeInfo field = waitFor("the title", () -> findText("Title"));
        Bundle text = new Bundle();
        text.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, title);
        check("a note is written", field.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text));
        click(waitFor("the way back", () -> findText("Back")));

        AccessibilityNodeInfo row = waitFor("the row of the note", this::row);
        AccessibilityAction delete = actionOf(row, "Delete");
        check("the row offers to delete it", delete != null);
        check("only the row offers it", actionOf(findText("New note"), "Delete") == null);
        check("the action is done", row.performAction(delete.getId()));
        waitFor("the note to be gone", () -> row() == null ? findText("New note") : null);
    }

    // The field of the title says the same for as long as its screen takes to leave.
    private AccessibilityNodeInfo row() {
        return findFirst(
                node ->
                        node.isClickable()
                                && !node.isEditable()
                                && textOf(node).startsWith(title));
    }

    private static AccessibilityAction actionOf(AccessibilityNodeInfo node, String label) {
        for (AccessibilityAction action : node.getActionList()) {
            if (label.contentEquals(String.valueOf(action.getLabel()))) {
                return action;
            }
        }
        return null;
    }

    private static void click(AccessibilityNodeInfo node) {
        node.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }
}
