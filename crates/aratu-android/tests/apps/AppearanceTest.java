package dev.aratu.tests;

import android.graphics.Bitmap;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Makes the `components` example light and dark in its settings and in those of the system, with the
 * bars of the system.
 */
public final class AppearanceTest extends AppTest {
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
        waitFor("a light app in a light system", () -> looks(false));
        shell("cmd uimode night yes");
        waitFor("a dark app in a dark system", () -> looks(true));
        check("the app follows the system", true);
        openInMode("yes");
        waitFor("a dark app that opens in a dark system", () -> looks(true));
        check("and starts as the system is", true);
    }

    private void chooseInApp() {
        choose("Dark");
        waitFor("a dark app with light icons in its bar", () -> looks(true));
        choose("Light");
        waitFor("a light app with dark icons in its bar", () -> looks(false));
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

    private AccessibilityNodeInfo looks(boolean isDark) {
        Bitmap screen = takePicture();
        int edge = brightness(screen.getPixel(4, screen.getHeight() / 2));
        boolean isAsAsked = isDark ? edge < DARK : edge > LIGHT;
        return isAsAsked && hasBarIcons(screen, isDark) ? findText("System") : null;
    }
}
