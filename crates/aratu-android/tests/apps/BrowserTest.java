package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;

import java.util.function.Supplier;

/** Uses the page of the `browser` example. A web view takes the taps of a finger, and no clicks by accessibility. */
abstract class BrowserTest extends AppTest {
    private static final int MOST_TAPS = 4;
    private static final long ANSWER_MILLIS = 2_500;
    private static final int LEAST_HEIGHT = 20;

    BrowserTest() {
        super("dev.aratu.browser");
    }

    private static boolean isWebView(AccessibilityNodeInfo node) {
        return "android.webkit.WebView".contentEquals(node.getClassName());
    }

    protected AccessibilityNodeInfo page() {
        return findFirst(node -> node.isScrollable() && isWebView(node));
    }

    // A page has the finger that taps for as long as its window waits for the focus, and on a slow computer that is a
    // long press.
    protected void tapInPageUntil(Supplier<AccessibilityNodeInfo> answer, Supplier<AccessibilityNodeInfo> find) {
        for (int taps = 0; taps < MOST_TAPS; taps++) {
            tapInPage(find);
            long deadline = SystemClock.uptimeMillis() + ANSWER_MILLIS;
            while (SystemClock.uptimeMillis() < deadline) {
                if (answer.get() != null) {
                    return;
                }
                SystemClock.sleep(FRAME_MILLIS);
            }
        }
        throw new AssertionError("nothing came of " + MOST_TAPS + " taps in the page");
    }

    protected void tapInPage(Supplier<AccessibilityNodeInfo> find) {
        waitFor("something of the page", find)
                .performAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN.getId());
        Rect last = new Rect();
        tap(boundsOf(waitFor("it to be seen and to rest", () -> {
            AccessibilityNodeInfo node = find.get();
            Rect now = node == null ? new Rect() : boundsOf(node);
            boolean canBeTapped = now.equals(last) && now.height() > LEAST_HEIGHT;
            last.set(now);
            return canBeTapped ? node : null;
        })));
    }
}
