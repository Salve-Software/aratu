package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.graphics.Bitmap;
import android.os.SystemClock;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.BooleanSupplier;

/** What the phone does for the `services` example: a screen that stays on, no bars, a network. */
public final class DeviceTest extends ServicesTest {
    private static final long NETWORK_MILLIS = 40_000;
    private static final long BARS_MILLIS = 1_000;

    @Override
    protected void runTests() {
        openApp();
        testScreen();
        testBars();
        testNetwork();
        open("Ask for a rating");
        waitFor("the page of the store", () -> isInFront() ? null : ui.getRootInActiveWindow());
        check("which another app shows", !isInFront());
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
    }

    private void testScreen() {
        check("the screen may go off", !keepsScreenOn());
        open("Keep the screen on");
        await("the screen to stay on", TIMEOUT_MILLIS, this::keepsScreenOn);
        open("Keep the screen on");
        await("it to go off again", TIMEOUT_MILLIS, () -> !keepsScreenOn());
    }

    private boolean keepsScreenOn() {
        String[] windows = shell("dumpsys window windows").split("Window #");
        return Arrays.stream(windows)
                .filter(window -> window.contains(app + "/"))
                .anyMatch(window -> window.contains("KEEP_SCREEN_ON"));
    }

    private void testBars() {
        reveal("Hide the bars");
        List<String> places = places();
        check("the clock is above the app", hasStatusBar());
        open("Hide the bars");
        SystemClock.sleep(BARS_MILLIS);
        check("nothing is above it without the bars", !hasStatusBar());
        checkEquals("nothing moves without them", places.toString(), places().toString());
        open("Hide the bars");
        SystemClock.sleep(BARS_MILLIS);
        check("the clock is back", hasStatusBar());
        checkEquals("nothing moves with them", places.toString(), places().toString());
    }

    private List<String> places() {
        List<String> places = new ArrayList<>();
        for (AccessibilityNodeInfo node : findAll(node -> node.getText() != null)) {
            places.add(textOf(node) + " " + boundsOf(node).toShortString());
        }
        return places;
    }

    // Where only the background of the app is, all pixels are alike.
    private boolean hasStatusBar() {
        int height = getContext().getSystemService(WindowManager.class).getMaximumWindowMetrics()
                .getWindowInsets().getInsetsIgnoringVisibility(WindowInsets.Type.statusBars()).top;
        Bitmap screen = ui.takeScreenshot().copy(Bitmap.Config.ARGB_8888, false);
        int[] pixels = new int[screen.getWidth() * height];
        screen.getPixels(pixels, 0, screen.getWidth(), 0, 0, screen.getWidth(), height);
        long others = Arrays.stream(pixels).filter(pixel -> pixel != pixels[0]).count();
        return others > height;
    }

    private void testNetwork() {
        check("there is a network", hasLine("There is a network"));
        shell("cmd connectivity airplane-mode enable");
        try {
            await("word that it is gone", NETWORK_MILLIS, () -> hasLine("There is no network"));
        } finally {
            shell("cmd connectivity airplane-mode disable");
        }
        await("word that it is back", NETWORK_MILLIS, () -> hasLine("There is a network"));
    }

    private boolean hasLine(String line) {
        return findFirst(node -> node.getText() != null && textOf(node).startsWith(line)) != null;
    }

    private void await(String what, long millis, BooleanSupplier condition) {
        long deadline = SystemClock.uptimeMillis() + millis;
        while (!condition.getAsBoolean() && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(200);
        }
        check(what, condition.getAsBoolean());
    }
}
