package dev.aratu.tests;

import android.graphics.Bitmap;
import android.graphics.Color;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Makes the `components` example light and dark in its settings and in those of the system, with the
 * bars of the system.
 */
public final class AppearanceTest extends AppTest {
    private static final int DARK = 60;
    private static final int LIGHT = 190;
    private static final int BAR_ROWS = 100;

    public AppearanceTest() {
        super("dev.aratu.components");
    }

    @Override
    protected void runTests() {
        String mode = shell("cmd uimode night").contains("yes") ? "yes" : "no";
        try {
            openInMode("no");
            chooseInApp();
            followSystem();
        } finally {
            shell("cmd uimode night " + mode);
        }
    }

    private void openInMode(String night) {
        shell("cmd uimode night " + night);
        openApp();
        waitFor("the settings", this::openSettings);
    }

    private void followSystem() {
        choose("System");
        waitFor("a light app in a light system", () -> looks(LIGHT, DARK));
        shell("cmd uimode night yes");
        waitFor("a dark app in a dark system", () -> looks(DARK, LIGHT));
        check("the app follows the system", true);
        openInMode("yes");
        waitFor("a dark app that opens in a dark system", () -> looks(DARK, LIGHT));
        check("and starts as the system is", true);
    }

    private void chooseInApp() {
        choose("Dark");
        waitFor("a dark app with light icons in its bar", () -> looks(DARK, LIGHT));
        choose("Light");
        waitFor("a light app with dark icons in its bar", () -> looks(LIGHT, DARK));
    }

    private AccessibilityNodeInfo openSettings() {
        AccessibilityNodeInfo settings = findText("A page of settings");
        if (settings != null) {
            settings.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        } else {
            AccessibilityNodeInfo list = findFirst(AccessibilityNodeInfo::isScrollable);
            if (list != null && findText("Dark") == null) {
                list.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
            }
        }
        return findText("Dark");
    }

    private void choose(String appearance) {
        waitFor("the choice of " + appearance, () -> findText(appearance))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        check(appearance + " is chosen", true);
    }

    private AccessibilityNodeInfo looks(int background, int icons) {
        Bitmap screen = ui.takeScreenshot().copy(Bitmap.Config.ARGB_8888, false);
        boolean isDark = background < icons;
        int edge = brightness(screen.getPixel(4, screen.getHeight() / 2));
        boolean hasIcon = false;
        for (int at = 0; at < screen.getWidth() * BAR_ROWS; at += 3) {
            int shown = brightness(screen.getPixel(at % screen.getWidth(), at / screen.getWidth()));
            hasIcon |= isDark ? shown > icons : shown < icons;
        }
        boolean isAsAsked = isDark ? edge < background : edge > background;
        return isAsAsked && hasIcon ? findText("System") : null;
    }

    private static int brightness(int color) {
        return (Color.red(color) + Color.green(color) + Color.blue(color)) / 3;
    }
}
