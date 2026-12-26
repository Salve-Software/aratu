package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeInfo;

/** Opens the menu of a native view in the `views` example. It is taller than its view. */
public final class MenuTest extends AppTest {
    private static final String[] OPTIONS = {"Speaker", "Headphones", "Television"};
    private static final int ROW_HEIGHT = 48;
    private static final int LEAST_ROW_HEIGHT = 40;
    private static final int MOST_DRAGS = 6;
    private static final int NEAR = 24;

    private Rect window;

    public MenuTest() {
        super("dev.aratu.views");
    }

    @Override
    protected void runTests() {
        window = getContext().getSystemService(WindowManager.class)
                .getMaximumWindowMetrics().getBounds();
        openApp();
        Rect page = boundsOf(waitFor("the list", () -> findText("A longer page")));
        dragBy(page, toPixels(160) - page.centerY());

        bringViewTo(window.bottom - toPixels(80));
        Rect low = view();
        check("it opens upwards near the end of the window", open().top < low.top);
        choose("Headphones");
        testMovingView();

        bringViewTo(window.top + toPixels(200));
        Rect high = view();
        check("it opens downwards near the start of the window", open().bottom > high.bottom);
        choose("Television");
    }

    private void testMovingView() {
        String scale = shell("settings get system font_scale").trim();
        Rect before = open();
        try {
            shell("settings put system font_scale 1.3");
            waitFor("larger texts", () -> menu().equals(before) ? null : wholeRow(OPTIONS[0]));
            SystemClock.sleep(SETTLING_MILLIS);
            Rect after = menu();
            press(KeyEvent.KEYCODE_BACK);
            waitFor("the end of the menu", () -> isOpen() ? null : findText("Output"));
            check("it follows its view (" + (after.bottom - before.bottom) + ")",
                    after.bottom == open().bottom);
            choose("Speaker");
        } finally {
            shell("settings put system font_scale " + (scale.equals("null") ? "1.0" : scale));
        }
    }

    private Rect open() {
        Rect view = view();
        tap(view);
        Rect first = boundsOf(waitFor("the menu", () -> isOpen() ? findText(OPTIONS[0]) : null));
        check("it grows out of its view",
                Math.abs(first.bottom - view.top) <= OPTIONS.length * toPixels(ROW_HEIGHT));
        return menu();
    }

    private Rect menu() {
        Rect menu = new Rect();
        for (String text : OPTIONS) {
            menu.union(boundsOf(waitFor(text + ", whole", () -> wholeRow(text))));
        }
        return menu;
    }

    private AccessibilityNodeInfo wholeRow(String text) {
        AccessibilityNodeInfo row = isOpen() ? findText(text) : null;
        return row != null && boundsOf(row).height() >= toPixels(LEAST_ROW_HEIGHT) ? row : null;
    }

    private void choose(String option) {
        tap(boundsOf(findText(option)));
        waitFor("the end of the menu", () -> isOpen() ? null : findText(option));
        check("a touch chooses " + option, true);
    }

    private boolean isOpen() {
        return findText("Output") == null;
    }

    private Rect view() {
        return boundsOf(waitFor("the view", () -> findFirst(
                node -> "android.widget.Spinner".contentEquals(node.getClassName()))));
    }

    private void bringViewTo(int place) {
        for (int attempt = 0; attempt < MOST_DRAGS; attempt++) {
            int missing = place - view().centerY();
            if (Math.abs(missing) <= toPixels(NEAR)) {
                return;
            }
            dragBy(boundsOf(findText("Output")), missing);
        }
        throw new AssertionError("the view did not get to " + place + ": " + view());
    }

    private void dragBy(Rect from, int down) {
        drag(from.centerX(), from.centerY(), 0, down, true);
        SystemClock.sleep(SETTLING_MILLIS);
    }
}
