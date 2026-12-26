package dev.aratu;

import android.app.Activity;
import android.content.ComponentCallbacks2;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.system.ErrnoException;
import android.system.Os;
import android.view.Display;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.WindowManager;

import java.util.HashMap;
import java.util.Map;
import java.util.function.Consumer;

/**
 * Runs an app inside of an activity, which makes it in its {@code onCreate} and passes its calls on.
 *
 * <p>Native code calls the package-private methods, from a thread of its own. The public ones are
 * for the main thread.
 */
public final class AratuDelegate {
    private static final long FIRST_FRAME_TIMEOUT_MILLIS = 2000;
    private static final String ENVIRONMENT_EXTRA = "aratu.environment";
    private static final Map<Activity, AratuDelegate> DELEGATES = new HashMap<>();

    private final Activity activity;
    private final Handler asyncHandler = Handler.createAsync(Looper.getMainLooper());
    private final ActivityRequests requests;
    private final Links links = new Links();
    private final InputReader input = new InputReader();
    private InsetsController insets;
    private Editor editor;
    private NativeViews nativeViews;
    private AccessView accessView;
    private Loupe loupe;
    private BackGesture backGesture;
    private boolean connected;
    private boolean firstFrameShown;
    private Runnable onWindowDrawn;

    public AratuDelegate(Activity activity) {
        this.activity = activity;
        requests = new ActivityRequests(activity);
        synchronized (DELEGATES) {
            DELEGATES.put(activity, this);
        }
    }

    /** Returns the delegate of the activity that a context belongs to, or null if it has none. */
    public static AratuDelegate of(Context context) {
        Context current = context;
        while (current != null && !(current instanceof Activity)) {
            boolean isWrapper = current instanceof ContextWrapper;
            current = isWrapper ? ((ContextWrapper) current).getBaseContext() : null;
        }
        synchronized (DELEGATES) {
            return DELEGATES.get(current);
        }
    }

    void readIntent(Bundle state) {
        if (state == null) {
            links.open(linkOf(activity.getIntent()));
        }
        setDevelopmentEnvironment(activity.getIntent());
    }

    public void onCreate(Bundle state) {
        drawEdgeToEdge();
        leaveFrameRateToNativeCode();
        insets = new InsetsController(activity, asyncHandler);
        editor = new Editor(activity, insets);
        activity.addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        nativeViews = new NativeViews(activity);
        editor.setOnActiveChanged(nativeViews::setEditing);
        accessView = new AccessView(activity, editor);
        input.listenTo(accessView);
        activity.addContentView(accessView, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        loupe = new Loupe(activity.getWindow().getDecorView());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backGesture = BackGesture.forNavigation(activity);
        }
    }

    private void setDevelopmentEnvironment(Intent intent) {
        boolean isDebuggable = (activity.getApplicationInfo().flags
                & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        String[] variables = isDebuggable ? intent.getStringArrayExtra(ENVIRONMENT_EXTRA) : null;
        if (variables == null) {
            return;
        }
        for (String variable : variables) {
            String[] parts = variable.split("=", 2);
            try {
                Os.setenv(parts[0], parts[1], true);
            } catch (ErrnoException invalid) {
                throw new IllegalArgumentException(variable, invalid);
            }
        }
    }

    // The format is translucent from the start because changing it later replaces the surface.
    @SuppressWarnings("deprecation")
    private void drawEdgeToEdge() {
        Window window = activity.getWindow();
        window.setDecorFitsSystemWindows(false);
        window.setFormat(PixelFormat.TRANSLUCENT);
        WindowManager.LayoutParams attributes = window.getAttributes();
        attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        window.setAttributes(attributes);
    }

    private void leaveFrameRateToNativeCode() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            activity.getWindow().setFrameRatePowerSavingsBalanced(false);
        }
    }

    private static String linkOf(Intent intent) {
        boolean hasLink = intent != null && Intent.ACTION_VIEW.equals(intent.getAction());
        return hasLink ? intent.getDataString() : null;
    }

    public void onNewIntent(Intent intent) {
        activity.setIntent(intent);
        links.open(linkOf(intent));
    }

    /** Gives the links with this scheme to the consumer instead of the app, until it is null. */
    public void interceptLinks(String scheme, Consumer<String> onLink) {
        links.intercept(scheme, onLink);
    }

    /** Starts an activity. The result is null if it was cancelled. */
    public void startForResult(Intent intent, Consumer<Intent> onResult) {
        requests.startForResult(intent, onResult);
    }

    /** Asks for the permissions that are missing, and tells whether all of them are given. */
    public void requestPermissions(String[] names, Consumer<Boolean> onAnswer) {
        requests.requestPermissions(names, onAnswer);
    }

    int permissionState(String[] names) {
        return requests.permissionState(names);
    }

    void openSettings() {
        activity.startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", activity.getPackageName(), null)));
    }

    public void onActivityResult(int code, int result, Intent data) {
        requests.finish(code, result, data);
    }

    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        requests.answerPermissions(code, names, answers);
    }

    public void onWindowFocusChanged(boolean hasFocus) {
        if (hasFocus) {
            nativeViews.returnFocusToTouchedView();
        }
    }

    public void onStart() {
        nativeViews.onAppVisibilityChanged(true);
    }

    public void onStop() {
        nativeViews.onAppVisibilityChanged(false);
    }

    public void onDestroy() {
        synchronized (DELEGATES) {
            DELEGATES.remove(activity);
        }
    }

    public void onTrimMemory(int level) {
        if (connected && level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            Native.memoryLow();
        }
    }

    void surfaceCreated() {
        firstFrameShown = false;
    }

    // The system keeps the splash screen until the window reports that it was drawn.
    void surfaceRedrawn(Runnable finished) {
        if (firstFrameShown) {
            finished.run();
            return;
        }
        onWindowDrawn = finished;
        asyncHandler.postDelayed(this::reportWindowDrawn, FIRST_FRAME_TIMEOUT_MILLIS);
    }

    private void reportWindowDrawn() {
        Runnable finished = onWindowDrawn;
        onWindowDrawn = null;
        if (finished != null) {
            finished.run();
        }
    }

    void connect() {
        activity.runOnUiThread(() -> {
            connected = true;
            insets.connect();
            accessView.connect();
        });
    }

    void firstFrameShown() {
        asyncHandler.post(() -> {
            firstFrameShown = true;
            reportWindowDrawn();
        });
    }

    void startEditing(String text, int anchor, int cursor, int inputType, boolean editable) {
        activity.runOnUiThread(() -> editor.start(text, anchor, cursor, inputType, editable));
    }

    void stopEditing() {
        activity.runOnUiThread(() -> editor.stop());
    }

    void showKeyboard() {
        activity.runOnUiThread(() -> editor.showKeyboard());
    }

    void hideKeyboard() {
        activity.runOnUiThread(() -> editor.hideKeyboard());
    }

    void holdKeyboard() {
        activity.runOnUiThread(() -> insets.holdKeyboard());
    }

    void releaseKeyboard(boolean visible) {
        activity.runOnUiThread(() -> insets.releaseKeyboard(visible));
    }

    void moveKeyboard(int inset, float progress, boolean finished) {
        asyncHandler.post(() -> insets.moveKeyboard(inset, progress, finished));
    }

    void showMenu(int left, int top, int right, int bottom) {
        activity.runOnUiThread(() -> editor.menu.show(new Rect(left, top, right, bottom)));
    }

    void hideMenu() {
        activity.runOnUiThread(() -> editor.menu.hide());
    }

    void showLoupe(float x, float y) {
        activity.runOnUiThread(() -> loupe.show(x, y));
    }

    void hideLoupe() {
        activity.runOnUiThread(() -> loupe.hide());
    }

    void updateAccessibility(int[] data, String[] texts, boolean isNewScreen) {
        activity.runOnUiThread(() -> accessView.update(data, texts, isNewScreen));
    }

    void performHaptic(int constant) {
        activity.runOnUiThread(
                () -> activity.getWindow().getDecorView().performHapticFeedback(constant));
    }

    String takeFirstLink() {
        return links.takeFirst();
    }

    int[] expectedWindow() {
        return InsetsController.expectedWindow(
                activity.getWindowManager().getCurrentWindowMetrics());
    }

    float fontScale() {
        return activity.getResources().getConfiguration().fontScale;
    }

    float highestRefreshRate() {
        Display display = activity.getDisplay();
        Display.Mode current = display.getMode();
        float highest = current.getRefreshRate();
        for (Display.Mode mode : display.getSupportedModes()) {
            boolean hasSameSize = mode.getPhysicalWidth() == current.getPhysicalWidth()
                    && mode.getPhysicalHeight() == current.getPhysicalHeight();
            if (hasSameSize) {
                highest = Math.max(highest, mode.getRefreshRate());
            }
        }
        return highest;
    }

    // A web view reads whether the theme is dark when it gets the configuration.
    void setAppearance(boolean isDark, boolean hasDarkBarIcons) {
        asyncHandler.post(() -> {
            activity.setTheme(isDark
                    ? android.R.style.Theme_DeviceDefault_NoActionBar
                    : android.R.style.Theme_DeviceDefault_Light_NoActionBar);
            nativeViews.dispatchConfiguration();
            WindowInsetsController bars = activity.getWindow().getInsetsController();
            int darkIcons = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (bars != null) {
                bars.setSystemBarsAppearance(hasDarkBarIcons ? darkIcons : 0, darkIcons);
            }
        });
    }

    void setCanGoBack(boolean canGoBack) {
        activity.runOnUiThread(() -> {
            input.setCanGoBack(canGoBack);
            if (backGesture != null) {
                backGesture.setEnabled(canGoBack);
            }
        });
    }

    @SuppressWarnings("deprecation")
    void leaveApp() {
        activity.runOnUiThread(activity::onBackPressed);
    }

    void postTask(long task) {
        asyncHandler.post(() -> Native.runTask(activity, task));
    }

    void addNativeView(int number, long serial, View view, int colorUnder) {
        nativeViews.add(number, serial, view, colorUnder);
    }

    void removeNativeView(int number) {
        asyncHandler.post(() -> nativeViews.remove(number));
    }

    void placeNativeViews(int[] placements) {
        nativeViews.place(placements);
    }

    void setNativeViewSurroundings(int[] surroundings) {
        asyncHandler.post(() -> nativeViews.setSurroundings(surroundings));
    }

    void touchNativeView(int number, long downTime, long eventTime, int action, int[] pointerIds,
            float[] pointerCoords, int device, int source) {
        nativeViews.touch(number, downTime, eventTime, action, pointerIds, pointerCoords, device,
                source);
    }
}
