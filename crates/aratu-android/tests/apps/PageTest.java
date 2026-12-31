package dev.aratu.tests;

import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;

import java.util.function.Supplier;

/** Scrolls the page of the `browser` example, and opens one that does not load. */
public final class PageTest extends BrowserTest {
    private static final String WAY_UP = "Scroll to the top";
    private static final String LAST_LINK = "Back to the top";
    private static final String CLOSED_ADDRESS = "https://127.0.0.1:49151";
    private static final String NAME = "Heron";
    private static final int TIMES_OPENED = 2;
    private static final int LEAST_HEIGHT = 500;
    private static final int MARGIN = 20;

    @Override
    protected void runTests() {
        for (int time = 0; time < TIMES_OPENED; time++) {
            setInTouchMode(time > 0);
            openApp();
            waitFor("the page to fill its place", () -> isInPlace(page()) ? page() : null);
            Rect title = boundsOf(waitFor("its title", () -> findText("The mangrove")));
            check("it is not enlarged: " + toPoints(title.left), title.left < toPixels(MARGIN + 4));
            SystemClock.sleep(SETTLING_MILLIS);
            check("it is at its top", findText(WAY_UP) == null);
        }
        PlainKeyboard.during(this, this::testBack);
        waitFor("all of the page", () -> findText(LAST_LINK));
        waitFor("no way up at the top", () -> findText(WAY_UP) == null ? page() : null);
        waitFor("the way up", () -> {
            page().performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
            return findText(WAY_UP);
        }).performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the way up to go", () -> findText(WAY_UP) == null ? page() : null);

        AccessibilityNodeInfo address = waitFor("the address", () -> field(false));
        address.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        Bundle text = new Bundle();
        text.putCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, CLOSED_ADDRESS);
        check("an address is written",
                address.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text));
        waitFor("the keyboard", () -> field(true))
                .performAction(AccessibilityAction.ACTION_IME_ENTER.getId());
        waitFor("the app to tell that it did not load", () -> findText("This page did not load"));
        waitFor("why", () -> findText("net::ERR_CONNECTION_REFUSED"));
    }

    private void testBack() {
        readAllWindows();
        AccessibilityNodeInfo address = field(false);
        Supplier<AccessibilityNodeInfo> field = () ->
                findFirst(node -> node.isEditable() && !node.equals(address));
        tapInPage(field);
        waitFor("the keyboard", () -> keyboard() == null ? null : page());
        PlainKeyboard.write(NAME);
        waitFor("what is typed", () -> textOf(field.get()).equals(NAME) ? page() : null);
        press(KeyEvent.KEYCODE_BACK);
        waitFor("no keyboard", () -> keyboard() == null ? page() : null);
        check("back hides the keyboard of a page", true);

        tapInPage(() -> findText("Down to the roots"));
        waitFor("a way back", () -> canGoBack() ? page() : null);
        SystemClock.sleep(SETTLING_MILLIS);
        press(KeyEvent.KEYCODE_BACK);
        waitFor("no way back", () -> canGoBack() ? null : page());
        check("back is for the app while the page has the focus", true);
    }

    private boolean canGoBack() {
        AccessibilityNodeInfo button = findText("Back");
        return button != null && button.isEnabled();
    }

    private static boolean isInPlace(AccessibilityNodeInfo page) {
        Rect bounds = new Rect();
        if (page != null) {
            page.getBoundsInScreen(bounds);
        }
        return bounds.height() > LEAST_HEIGHT;
    }

    private AccessibilityNodeInfo field(boolean hasKeyboard) {
        return findFirst(node -> node.isEditable() && node.isFocused() == hasKeyboard);
    }
}
