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
    private static final long LEAVING_MILLIS = 1_500;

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

    protected void choose(AccessibilityNodeInfo name) {
        AccessibilityNodeInfo row = name;
        while (row != null && !row.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            row = row.getParent();
        }
        check("a row takes the click", row != null);
    }

    protected String endProcess() {
        String process = shell("pidof " + app);
        SystemClock.sleep(LEAVING_MILLIS);
        shell("am kill " + app);
        check("the system ends the process meanwhile", shell("pidof " + app).isEmpty());
        return process;
    }

    // The system asks which app it is, or whether it is the one of the last time: "Complete action using Aratu tests".
    protected void openWith(String nameOfScreen) {
        AccessibilityNodeInfo offered = waitFor("the apps", () -> overTheApp(node ->
                textOf(node).equals(nameOfScreen) || textOf(node).endsWith(" Aratu tests")));
        if (textOf(offered).equals(nameOfScreen)) {
            SystemClock.sleep(SETTLING_MILLIS);
            tap(boundsOf(offered));
        }
        choose(waitFor("a choice", () -> overTheApp(
                node -> textOf(node).equals("Just once") && node.isEnabled())));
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
