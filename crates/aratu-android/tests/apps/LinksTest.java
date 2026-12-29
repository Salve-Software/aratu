package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;

/** Opens addresses from the `services` example, one of which no app takes, and one that it takes itself. */
public final class LinksTest extends ServicesTest {
    private static final String OWN = "https://services.aratu.example/boats/3";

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

        shell("pm set-app-links --package " + app + " 1 all");
        shell("am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d " + OWN);
        waitFor("the app with its address", () -> findText("Opened by " + OWN));
        check("an address of its site opens the app", isInFront());
    }
}
