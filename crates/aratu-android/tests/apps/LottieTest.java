package dev.aratu.tests;

import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Has the boat and the check mark of the `samples` example play, both animations of Lottie files. The app
 * works while they move, and not before or after.
 */
public final class LottieTest extends AppTest {
    private static final long A_WHILE_MILLIS = 1_000;
    private static final long TICKS_AT_REST = 3;
    private static final int USER_TIME = 11;
    private static final int SYSTEM_TIME = 12;

    public LottieTest() {
        super("dev.aratu.samples");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the sample", () -> reveal("Crossing"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        AccessibilityNodeInfo send = waitFor("its button", () -> findText("Send"));
        SystemClock.sleep(3 * SETTLING_MILLIS);
        check("the boat waits", ticksInAWhile() <= TICKS_AT_REST);
        send.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("word that it is on its way", () -> findText("On the way…"));
        check("the boat rocks", ticksInAWhile() > TICKS_AT_REST);
        waitFor("the check mark", () -> findFirst(node ->
                "Sent".contentEquals(String.valueOf(node.getContentDescription()))));
        SystemClock.sleep(3 * SETTLING_MILLIS);
        check("nothing moves at its end", ticksInAWhile() <= TICKS_AT_REST);
    }

    private AccessibilityNodeInfo reveal(String text) {
        AccessibilityNodeInfo found = findText(text);
        AccessibilityNodeInfo list = findFirst(AccessibilityNodeInfo::isScrollable);
        if (found == null && list != null) {
            list.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
        }
        return found;
    }

    private long ticksInAWhile() {
        long before = ticks();
        SystemClock.sleep(A_WHILE_MILLIS);
        return ticks() - before;
    }

    // Hundredths of a second in which any thread of the app ran.
    private long ticks() {
        String told = shell("cat /proc/" + shell("pidof " + app).trim() + "/stat");
        String[] afterTheName = told.substring(told.lastIndexOf(')') + 2).split(" ");
        return Long.parseLong(afterTheName[USER_TIME]) + Long.parseLong(afterTheName[SYSTEM_TIME]);
    }
}
