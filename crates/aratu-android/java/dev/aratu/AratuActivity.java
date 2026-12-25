package dev.aratu;

import android.app.NativeActivity;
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
import android.view.SurfaceHolder;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsetsController;
import android.view.WindowManager;

import java.util.function.Consumer;

/**
 * The activity that hosts an app. The native library draws and receives touches and keys; this
 * class forwards the rest: insets, the input method, accessibility and links.
 *
 * <p>Native code calls the package-private methods, from a thread of its own. The public ones are
 * for the Java code of other crates, on the main thread.
 */
public final class AratuActivity extends NativeActivity {
    private static final long FIRST_FRAME_TIMEOUT_MILLIS = 2000;
    private static final String ENVIRONMENT_EXTRA = "aratu.environment";

    private final Handler asyncHandler = Handler.createAsync(Looper.getMainLooper());
    private final ActivityRequests requests = new ActivityRequests(this);
    private final Links links = new Links();
    private InsetsController insets;
    private Editor editor;
    private NativeViews nativeViews;
    private AccessView accessView;
    private Loupe loupe;
    private BackGesture backGesture;
    private boolean connected;
    private boolean firstFrameShown;
    private Runnable onWindowDrawn;

    @Override
    protected void onCreate(Bundle state) {
        if (state == null) {
            links.open(linkOf(getIntent()));
        }
        setDevelopmentEnvironment(getIntent());
        super.onCreate(state);
        drawEdgeToEdge();
        leaveFrameRateToNativeCode();
        insets = new InsetsController(this, asyncHandler);
        editor = new Editor(this, insets);
        addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        nativeViews = new NativeViews(this);
        editor.setOnActiveChanged(nativeViews::setEditing);
        accessView = new AccessView(this, editor);
        addContentView(accessView, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        loupe = new Loupe(getWindow().getDecorView());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backGesture = BackGesture.forNavigation(this);
        }
    }

    private void setDevelopmentEnvironment(Intent intent) {
        boolean isDebuggable = (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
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
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().setFormat(PixelFormat.TRANSLUCENT);
        WindowManager.LayoutParams window = getWindow().getAttributes();
        window.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        getWindow().setAttributes(window);
    }

    private void leaveFrameRateToNativeCode() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            getWindow().setFrameRatePowerSavingsBalanced(false);
        }
    }

    private static String linkOf(Intent intent) {
        boolean hasLink = intent != null && Intent.ACTION_VIEW.equals(intent.getAction());
        return hasLink ? intent.getDataString() : null;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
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
        startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", getPackageName(), null)));
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        requests.finish(code, result, data);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        super.onRequestPermissionsResult(code, names, answers);
        requests.answerPermissions(code, names, answers);
    }

    @Override
    public void onAttachedToWindow() {
        super.onAttachedToWindow();
        nativeViews.holdTouchesUntilRefresh(false);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            nativeViews.returnFocusToTouchedView();
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        nativeViews.onAppVisibilityChanged(true);
    }

    @Override
    protected void onStop() {
        nativeViews.onAppVisibilityChanged(false);
        super.onStop();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (connected && level >= TRIM_MEMORY_RUNNING_LOW) {
            Native.memoryLow();
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        firstFrameShown = false;
        super.surfaceCreated(holder);
    }

    // The system keeps the splash screen until the window reports that it was drawn.
    @Override
    public void surfaceRedrawNeededAsync(SurfaceHolder holder, Runnable finished) {
        surfaceRedrawNeeded(holder);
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
        runOnUiThread(() -> {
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
        runOnUiThread(() -> editor.start(text, anchor, cursor, inputType, editable));
    }

    void stopEditing() {
        runOnUiThread(() -> editor.stop());
    }

    void showKeyboard() {
        runOnUiThread(() -> editor.showKeyboard());
    }

    void hideKeyboard() {
        runOnUiThread(() -> editor.hideKeyboard());
    }

    void holdKeyboard() {
        runOnUiThread(() -> insets.holdKeyboard());
    }

    void releaseKeyboard(boolean visible) {
        runOnUiThread(() -> insets.releaseKeyboard(visible));
    }

    void moveKeyboard(int inset, float progress, boolean finished) {
        asyncHandler.post(() -> insets.moveKeyboard(inset, progress, finished));
    }

    void showMenu(int left, int top, int right, int bottom) {
        runOnUiThread(() -> editor.menu.show(new Rect(left, top, right, bottom)));
    }

    void hideMenu() {
        runOnUiThread(() -> editor.menu.hide());
    }

    void showLoupe(float x, float y) {
        runOnUiThread(() -> loupe.show(x, y));
    }

    void hideLoupe() {
        runOnUiThread(() -> loupe.hide());
    }

    void updateAccessibility(int[] data, String[] texts, boolean isNewScreen) {
        runOnUiThread(() -> accessView.update(data, texts, isNewScreen));
    }

    void performHaptic(int constant) {
        runOnUiThread(() -> getWindow().getDecorView().performHapticFeedback(constant));
    }

    String takeFirstLink() {
        return links.takeFirst();
    }

    int[] expectedWindow() {
        return InsetsController.expectedWindow(getWindowManager().getCurrentWindowMetrics());
    }

    float fontScale() {
        return getResources().getConfiguration().fontScale;
    }

    float highestRefreshRate() {
        Display.Mode current = getDisplay().getMode();
        float highest = current.getRefreshRate();
        for (Display.Mode mode : getDisplay().getSupportedModes()) {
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
            setTheme(isDark
                    ? android.R.style.Theme_DeviceDefault_NoActionBar
                    : android.R.style.Theme_DeviceDefault_Light_NoActionBar);
            nativeViews.dispatchConfiguration();
            WindowInsetsController bars = getWindow().getInsetsController();
            int darkIcons = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (bars != null) {
                bars.setSystemBarsAppearance(hasDarkBarIcons ? darkIcons : 0, darkIcons);
            }
        });
    }

    void setCanGoBack(boolean canGoBack) {
        runOnUiThread(() -> {
            if (backGesture != null) {
                backGesture.setEnabled(canGoBack);
            }
        });
    }

    @SuppressWarnings("deprecation")
    void leaveApp() {
        runOnUiThread(() -> super.onBackPressed());
    }

    void postTask(long task) {
        asyncHandler.post(() -> Native.runTask(this, task));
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
