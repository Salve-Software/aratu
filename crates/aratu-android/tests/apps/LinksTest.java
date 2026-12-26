package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/** Opens addresses from the `services` example: one that no app takes, and one that some do. */
public final class LinksTest extends AppTest {
    private static final long SCROLL_MILLIS = 700;

    public LinksTest() {
        super("dev.aratu.services");
    }

    @Override
    protected void runTests() {
        openApp();
        open("Call a boat");
        waitFor("word that no app opened it", () -> findText("No app opened it"));
        check("an address of no app leaves this one in front", isInFront());

        openApp();
        open("Open a map");
        waitFor("the app with the map", () -> isInFront() ? null : ui.getRootInActiveWindow());
        check("an app took the address", !isInFront());
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
    }

    private boolean isInFront() {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        return root == null || app.contentEquals(root.getPackageName());
    }

    private void open(String title) {
        AccessibilityNodeInfo row = waitFor("the row to " + title, () -> {
            AccessibilityNodeInfo found = rowOf(title);
            if (found == null) {
                scrollOn();
            }
            return found;
        });
        check("a tap: " + title, row.performAction(AccessibilityNodeInfo.ACTION_CLICK));
    }

    private AccessibilityNodeInfo rowOf(String title) {
        return findFirst(node -> node.isClickable() && textOf(node).startsWith(title));
    }

    private void scrollOn() {
        AccessibilityNodeInfo screen = findFirst(AccessibilityNodeInfo::isScrollable);
        if (screen != null) {
            screen.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
            SystemClock.sleep(SCROLL_MILLIS);
        }
    }
}
