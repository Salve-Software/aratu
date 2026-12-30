package dev.aratu.tests;

import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** A test that taps rows of the `services` example, wherever they are on its long page. */
abstract class ServicesTest extends AppTest {
    private static final long SCROLL_MILLIS = 700;
    // A screen that comes back is empty for a moment, and what was scrolled past does not come again.
    private static final long LOOK_MILLIS = 200;

    protected ServicesTest() {
        super("dev.aratu.services");
    }

    protected boolean isInFront() {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        return root == null || app.contentEquals(root.getPackageName());
    }

    protected AccessibilityNodeInfo reveal(String title) {
        return waitFor("the row: " + title, () -> {
            AccessibilityNodeInfo found = rowOf(title);
            if (found == null) {
                SystemClock.sleep(LOOK_MILLIS);
                found = rowOf(title);
            }
            if (found == null) {
                scrollOn();
            }
            return found;
        });
    }

    protected void open(String title) {
        AccessibilityNodeInfo row = reveal(title);
        check("a tap: " + title, row.performAction(AccessibilityNodeInfo.ACTION_CLICK));
    }

    protected boolean says(String line) {
        return findFirst(node -> textOf(node).contains(line)) != null;
    }

    protected AccessibilityNodeInfo overTheApp(Predicate<AccessibilityNodeInfo> predicate) {
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        if (root == null || app.contentEquals(root.getPackageName())) {
            return null;
        }
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        collect(root, predicate, found);
        return found.isEmpty() ? null : found.get(0);
    }

    // The row around the name takes the click.
    protected void choose(AccessibilityNodeInfo name) {
        AccessibilityNodeInfo row = name;
        while (row != null && !row.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            row = row.getParent();
        }
        check("a row takes the click", row != null);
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
