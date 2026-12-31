package dev.aratu.tests;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.Activity;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeoutException;
import java.util.function.BooleanSupplier;
import java.util.function.Predicate;
import java.util.function.Supplier;

/**
 * A test that drives an app from outside, and reads its screen from the accessibility nodes. With the
 * argument {@code host} it drives the same app in the activity of another.
 */
abstract class AppTest extends Instrumentation {
    protected static final long TIMEOUT_MILLIS = 8_000;
    protected static final long FRAME_MILLIS = 16;
    protected static final long SETTLING_MILLIS = 400;
    protected static final int DARK = 60;
    protected static final int LIGHT = 190;
    private static final int BAR_ROWS = 100;
    private static final int STEPS = 12;
    private static final int RESTING_STEPS = 12;
    private static final long TAP_MILLIS = 50;
    private static final long LEAVING_MILLIS = 1_500;
    private static final long REPLACEMENT_MILLIS = 700;

    private static final String HOST = "dev.aratu.hosted";

    protected String app;
    protected UiAutomation ui;
    private String activity = "dev.aratu.AratuActivity";
    private final StringBuilder log = new StringBuilder();

    protected AppTest(String app) {
        this.app = app;
    }

    protected abstract void runTests();

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        if (arguments.getString("host") != null) {
            app = HOST;
            activity = HOST + ".HostActivity";
        }
        start();
    }

    @Override
    public void onStart() {
        ui = getUiAutomation();
        Bundle result = new Bundle();
        try {
            runTests();
            result.putString("stream", log + "ok\n");
            finish(Activity.RESULT_OK, result);
        } catch (AssertionError | RuntimeException failure) {
            result.putString("stream", log + "FAILED: " + failure + "\n" + describeScreen());
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    protected boolean isHosted() {
        return app.equals(HOST);
    }

    protected void openApp() {
        startApp();
        SystemClock.sleep(REPLACEMENT_MILLIS);
        waitFor("the window to stop sliding in", this::windowInPlace);
    }

    private AccessibilityNodeInfo windowInPlace() {
        AccessibilityNodeInfo window = findFirst(node -> true);
        return window != null && window.refresh() && boundsOf(window).left == 0 ? window : null;
    }

    protected void startApp() {
        getContext().startActivity(fromTheLauncher().addFlags(Intent.FLAG_ACTIVITY_CLEAR_TASK));
    }

    protected void comeBackToApp() {
        getContext().startActivity(fromTheLauncher());
    }

    private Intent fromTheLauncher() {
        return new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .setClassName(app, activity)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    // `ui.getWindows()` tells then of the keyboard, and of what is over the app.
    protected void readAllWindows() {
        AccessibilityServiceInfo service = ui.getServiceInfo();
        service.flags |= AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS;
        ui.setServiceInfo(service);
    }

    // Only after `readAllWindows`.
    protected Rect keyboard() {
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            if (window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                Rect bounds = new Rect();
                window.getBoundsInScreen(bounds);
                return bounds;
            }
        }
        return null;
    }

    protected void send(int action, long start, float x, float y) {
        MotionEvent event = MotionEvent.obtain(
                start, SystemClock.uptimeMillis(), action, x, y, 0);
        event.setSource(InputDevice.SOURCE_TOUCHSCREEN);
        ui.injectInputEvent(event, true);
        event.recycle();
    }

    protected void tap(Rect target) {
        long start = SystemClock.uptimeMillis();
        send(MotionEvent.ACTION_DOWN, start, target.exactCenterX(), target.exactCenterY());
        SystemClock.sleep(TAP_MILLIS);
        send(MotionEvent.ACTION_UP, start, target.exactCenterX(), target.exactCenterY());
    }

    protected void drag(float x, float y, float across, float down, boolean rests) {
        long start = SystemClock.uptimeMillis();
        send(MotionEvent.ACTION_DOWN, start, x, y);
        for (int step = 1; step <= STEPS + (rests ? RESTING_STEPS : 0); step++) {
            SystemClock.sleep(FRAME_MILLIS);
            float part = Math.min((float) step / STEPS, 1);
            send(MotionEvent.ACTION_MOVE, start, x + across * part, y + down * part);
        }
        send(MotionEvent.ACTION_UP, start, x + across, y + down);
    }

    protected int toPixels(int points) {
        return Math.round(points * density());
    }

    protected int toPoints(int pixels) {
        return Math.round(pixels / density());
    }

    private float density() {
        return getContext().getResources().getDisplayMetrics().density;
    }

    protected String shell(String command) {
        try (InputStream said = new ParcelFileDescriptor.AutoCloseInputStream(
                ui.executeShellCommand(command))) {
            return new String(said.readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException unread) {
            throw new AssertionError(command, unread);
        }
    // The system ends only what nobody sees, so somebody has left the app before.
    protected String endProcess() {
        String process = shell("pidof " + app);
        SystemClock.sleep(LEAVING_MILLIS);
        shell("am kill " + app);
        check("the system ends the process meanwhile", shell("pidof " + app).isEmpty());
        return process;
    }

    }

    protected void press(int key) {
        press(key, 0);
    }

    protected void press(int key, int meta) {
        long start = SystemClock.uptimeMillis();
        for (int action : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            ui.injectInputEvent(
                    new KeyEvent(start, SystemClock.uptimeMillis(), action, key, 0, meta), true);
        }
    }

    protected static void write(AccessibilityNodeInfo field, String text) {
        Bundle written = new Bundle();
        written.putCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text);
        field.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, written);
    }

    protected static String textOf(AccessibilityNodeInfo node) {
        return String.valueOf(node.getText());
    }

    protected static Rect boundsOf(AccessibilityNodeInfo node) {
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        return bounds;
    }

    protected List<AccessibilityNodeInfo> findAll(Predicate<AccessibilityNodeInfo> predicate) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (root == null && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(50);
            root = ui.getRootInActiveWindow();
        }
        if (root != null && app.contentEquals(root.getPackageName())) {
            collect(root, predicate, found);
        }
        return found;
    }

    protected static void collect(AccessibilityNodeInfo node,
            Predicate<AccessibilityNodeInfo> predicate, List<AccessibilityNodeInfo> found) {
        if (predicate.test(node)) {
            found.add(node);
        }
        for (int index = 0; index < node.getChildCount(); index++) {
            AccessibilityNodeInfo child = node.getChild(index);
            if (child != null) {
                collect(child, predicate, found);
            }
        }
    }

    protected AccessibilityNodeInfo findFirst(Predicate<AccessibilityNodeInfo> predicate) {
        List<AccessibilityNodeInfo> found = findAll(predicate);
        return found.isEmpty() ? null : found.get(0);
    }

    protected AccessibilityNodeInfo findText(String text) {
        return findFirst(node -> node.getText() != null && textOf(node).equals(text));
    }

    protected void check(String what, boolean condition) {
        if (!condition) {
            throw new AssertionError("expected that " + what);
        }
        log.append("  ").append(what).append('\n');
    }

    protected void checkEquals(String what, String expected, String actual) {
        if (!actual.equals(expected)) {
            throw new AssertionError(what + ": expected " + expected + ", found " + actual);
        }
        log.append("  ").append(what).append(": ").append(actual).append('\n');
    }

    protected void await(String what, BooleanSupplier condition) {
        await(what, TIMEOUT_MILLIS, condition);
    }

    protected void await(String what, long millis, BooleanSupplier condition) {
        long deadline = SystemClock.uptimeMillis() + millis;
        boolean holds = condition.getAsBoolean();
        while (!holds && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(100);
            holds = condition.getAsBoolean();
        }
        check(what, holds);
    }

    protected AccessibilityNodeInfo waitFor(String what, Supplier<AccessibilityNodeInfo> find) {
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (SystemClock.uptimeMillis() < deadline) {
            AccessibilityNodeInfo found = find.get();
            if (found != null) {
                return found;
            }
            SystemClock.sleep(50);
        }
        throw new AssertionError("timed out waiting for " + what);
    }

    protected boolean becomesIdle(long silenceMillis) {
        try {
            ui.waitForIdle(silenceMillis, TIMEOUT_MILLIS);
            return true;
        } catch (TimeoutException neverIdle) {
            return false;
        }
    }

    protected Bitmap takePicture() {
        return ui.takeScreenshot().copy(Bitmap.Config.ARGB_8888, false);
    }

    protected static boolean hasBarIcons(Bitmap screen, boolean areLight) {
        for (int at = 0; at < screen.getWidth() * BAR_ROWS; at += 3) {
            int shown = brightness(screen.getPixel(at % screen.getWidth(), at / screen.getWidth()));
            if (areLight ? shown > LIGHT : shown < DARK) {
                return true;
            }
        }
        return false;
    }

    protected static int brightness(int color) {
        return (Color.red(color) + Color.green(color) + Color.blue(color)) / 3;
    }

    private String describeScreen() {
        StringBuilder nodes = new StringBuilder("On the screen:\n");
        for (AccessibilityNodeInfo node : findAll(node -> true)) {
            nodes.append("  ").append(node.getClassName()).append(' ').append(node.getText())
                    .append(' ').append(boundsOf(node).toShortString()).append('\n');
        }
        return nodes.toString();
    }
}
