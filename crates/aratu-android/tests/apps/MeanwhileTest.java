package dev.aratu.tests;

import android.Manifest.permission;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Takes a photo for the `services` example with the camera app, and signs in with the browser, while the system
 * ends the process of the example.
 */
public final class MeanwhileTest extends ServicesTest {
    @Override
    protected void runTests() {
        ui.grantRuntimePermission(app, permission.CAMERA);
        openApp();
        open("Take a photo");
        waitFor("the camera", () -> partOfTheCamera("shutter_button"));
        endProcess();
        choose(partOfTheCamera("shutter_button"));
        choose(waitFor("a photo to keep", () -> partOfTheCamera("done_button")));
        waitFor("the photo", () -> findFirst(
                node -> "The photo that you took".contentEquals(String.valueOf(node.getContentDescription()))));
        check("the next process has the photo", true);

        openPageAndEndProcess();
        tap(boundsOf(continueAsAna()));
        reveal("Sign out, Ana");
        check("and the user is signed in there", true);
        open("Sign out");

        openPageAndEndProcess();
        shell("am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE"
                + " -d aratu-services://signed-in?user=Bia");
        reveal("Sign out, Bia");
        check("also by a browser that opens the last link", true);
        open("Sign out");
    }

    private void openPageAndEndProcess() {
        open("Sign in");
        waitFor("the page", this::continueAsAna);
        endProcess();
    }

    private AccessibilityNodeInfo partOfTheCamera(String name) {
        return overTheApp(node -> {
            String id = node.getViewIdResourceName();
            return id != null && id.endsWith("/" + name) && node.isEnabled();
        });
    }

    private AccessibilityNodeInfo continueAsAna() {
        return overTheApp(node -> textOf(node).equals("Continue as Ana"));
    }
}
