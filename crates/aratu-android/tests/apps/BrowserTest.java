package dev.aratu.tests;

import android.graphics.Rect;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;

import java.util.function.Supplier;

/** Uses the page of the `browser` example. A web view takes the taps of a finger, and no clicks by accessibility. */
abstract class BrowserTest extends AppTest {
    BrowserTest() {
        super("dev.aratu.browser");
    }

    private static boolean isWebView(AccessibilityNodeInfo node) {
        return "android.webkit.WebView".contentEquals(node.getClassName());
    }

    protected AccessibilityNodeInfo page() {
        return findFirst(node -> node.isScrollable() && isWebView(node));
    }

    protected void tapInPage(Supplier<AccessibilityNodeInfo> find) {
        waitFor("something of the page", find)
                .performAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN.getId());
        Rect window = boundsOf(findFirst(BrowserTest::isWebView));
        Rect last = new Rect();
        tap(boundsOf(waitFor("it to be seen and to rest", () -> {
            AccessibilityNodeInfo node = find.get();
            Rect now = node == null ? new Rect() : boundsOf(node);
            boolean rests = now.equals(last) && now.bottom < window.bottom;
            last.set(now);
            return rests ? node : null;
        })));
    }
}
