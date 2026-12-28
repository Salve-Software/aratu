package dev.aratu.tests;

import android.graphics.Bitmap;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/** Looks at the clock over a picture of the `samples` example, and over the page below it. */
public final class BarIconsTest extends AppTest {
    private static final long SCROLL_MILLIS = 700;
    private static final String SAMPLE = "Header";

    public BarIconsTest() {
        super("dev.aratu.samples");
    }

    @Override
    protected void runTests() {
        String mode = shell("cmd uimode night").contains("yes") ? "yes" : "no";
        try {
            shell("cmd uimode night no");
            openApp();
            waitFor("dark icons on a white page", () -> hasIcons(false, "Rows"));
            check("the icons are dark on a white page", true);
            waitFor("the sample", this::openSample);
            waitFor("light icons on a dark picture", () -> hasIcons(true, "Today"));
            check("and light on a dark picture", true);
            scroll(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
            waitFor("dark icons below it", () -> hasIcons(false, "Tomorrow"));
            check("they are dark again as the picture is gone", true);
        } finally {
            shell("cmd uimode night " + mode);
        }
    }

    private AccessibilityNodeInfo openSample() {
        AccessibilityNodeInfo row = findText(SAMPLE);
        if (row == null || !row.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            scroll(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
        }
        return findText("Today");
    }

    private void scroll(int action) {
        AccessibilityNodeInfo screen = findFirst(AccessibilityNodeInfo::isScrollable);
        if (screen != null) {
            screen.performAction(action);
            SystemClock.sleep(SCROLL_MILLIS);
        }
    }

    private AccessibilityNodeInfo hasIcons(boolean areLight, String text) {
        Bitmap screen = takePicture();
        return hasBarIcons(screen, areLight) ? findText(text) : null;
    }
}
