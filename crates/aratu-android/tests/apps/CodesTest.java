package dev.aratu.tests;

import android.Manifest.permission;

/** Opens the viewfinder of the `services` example, before whose camera the emulator holds a picture with a code. */
public final class CodesTest extends ServicesTest {
    private static final String CODE = "https://tide.example/harbors/7";

    @Override
    protected void runTests() {
        ui.grantRuntimePermission("dev.aratu.services", permission.CAMERA);
        openApp();
        open("Open the viewfinder");
        waitFor("the code before the camera", () -> findText(CODE));
        check("the app reads what its camera sees", true);
    }
}
