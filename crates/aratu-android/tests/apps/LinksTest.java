package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.content.Intent;
import android.os.Build;

/** Opens addresses from the `services` example, one of which no app takes, and one that it takes itself. */
public final class LinksTest extends ServicesTest {
    private static final String OWN = "https://services.aratu.example/boats/3";
    private static final String WHO_HAS_A_MAP =
            "cmd package query-activities -a android.intent.action.VIEW -d geo:0,0";
    private static final int FROM_THE_LIST_OF_OPEN_APPS =
            Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY;

    @Override
    protected void runTests() {
        openApp();
        open("Call a boat");
        waitFor("word that no app opened it", () -> findText("No app opened it"));
        check("an address of no app leaves this one in front", isInFront());

        if (!shell(WHO_HAS_A_MAP).contains("No activities")) {
            openMap();
        }
        shell(Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                ? "pm set-app-links --package " + app + " 1 all"
                : "pm set-app-link " + app + " always");
        startWithOwnAddress("");
        waitFor("the app with its address", () -> findText("Opened by " + OWN));
        check("an address of its site opens the app", isInFront());

        shell("am force-stop " + app);
        waitFor("its end", () -> isInFront() ? null : ui.getRootInActiveWindow());
        startWithOwnAddress("-f " + FROM_THE_LIST_OF_OPEN_APPS);
        waitFor("the app once more", () -> findText("Services"));
        check("the first address is not opened again", findText("Opened by " + OWN) == null);
    }

    private void openMap() {
        openApp();
        open("Open a map");
        waitFor("the app with the map", () -> isInFront() ? null : ui.getRootInActiveWindow());
        check("an app took the address", !isInFront());
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
    }

    private void startWithOwnAddress(String flags) {
        shell("am start " + flags + " -a android.intent.action.VIEW"
                + " -c android.intent.category.BROWSABLE -d " + OWN);
    }
}
