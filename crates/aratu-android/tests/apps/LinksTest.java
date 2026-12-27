package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;

/** Opens addresses from the `services` example: one that no app takes, and one that some do. */
public final class LinksTest extends ServicesTest {
    @Override
    protected void runTests() {
        openApp();
        open("Call a boat");
        waitFor("word that no app opened it", () -> findText("No app opened it"));
        check("an address of no app leaves this one in front", isInFront());

        openApp();
        open("Open a map");
        waitFor("the app with the map", () -> isInFront() ? null : ui.getRootInActiveWindow());
        check("an app took the address", !isInFront());
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
    }
}
