package dev.aratu;

import android.app.Activity;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.res.Configuration;
import android.content.res.Resources;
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
import java.util.function.BiConsumer;
import java.util.function.Consumer;

/**
 * Runs an app inside of an activity, which makes it a field and passes on the calls that are its
 * methods here, after its own {@code super}. It hears of the rest by itself.
 *
 * <p>Native code calls the package-private methods, from any thread. The public ones are for the
 * main thread.
 */
public final class AratuDelegate {
    private static final String ENVIRONMENT_EXTRA = "aratu.environment";
    private static final String LINK_BESIDE_A_NOTIFICATION = "link";
    private static final String AWAITED_LINK = "dev.aratu.awaited_link";
    private static final int LIGHT_ICONS = 1;
    private static final int DARK_ICONS = 2;
    private static final Map<Activity, AratuDelegate> DELEGATES = new HashMap<>();

    private final Activity activity;
    private final Handler asyncHandler = Handler.createAsync(Looper.getMainLooper());
    private final ActivityRequests requests;
    private final Around around = new Around();
    private boolean runsOnMainThread;
    private Consumer<Boolean> onAppearanceChanged = isDark -> {};
    private Native app;
    private Links links;
    private UserPreferences preferences;
    private WindowSurface surface;
    private InputReader input;
    private InsetsController insets;
    private Editor editor;
    private NativeViews nativeViews;
    private AccessView accessView;
    private Loupe loupe;
    private BackGesture backGesture;
    private boolean isDark;
    private int topIcons;
    private int bottomIcons;

    public AratuDelegate(Activity activity) {
        this.activity = activity;
        requests = new ActivityRequests(activity);
    }

    /**
     * Runs the app on the main thread, and not on one of its own. It comes before
     * {@link #onCreate}. The manifest can ask for it too, with {@code dev.aratu.main_thread}.
     */
    public void setRunsOnMainThread(boolean runsOnMainThread) {
        this.runsOnMainThread = runsOnMainThread;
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

    /** Tells whether the app is dark, at first and each time that it changes. */
    public void setOnAppearanceChanged(Consumer<Boolean> onAppearanceChanged) {
        this.onAppearanceChanged = onAppearanceChanged;
    }

    /**
     * Gives the app a value, which it reads with {@code given}: a String, a Number, a Boolean, or a
     * List or a Map of these. Before {@link #onCreate} it has it as it opens, and it follows a new one.
     */
    public void setValue(Object value) {
        around.give(value);
    }

    /** Hears on the main thread what the app tells with {@code answer}, of the same types. */
    public void setOnAnswer(Consumer<Object> onAnswer) {
        around.setOnAnswer(onAnswer);
    }

    /**
     * Returns what an activity answers {@code getSystemService} with, from the answer of its
     * {@code super}. Menus of native views then open over the window, and are not cut by the view.
     */
    public Object getSystemService(String name, Object service) {
        boolean isForMenu = Context.WINDOW_SERVICE.equals(name) && nativeViews != null
                && PopupWindows.isAskedByPopup();
        return isForMenu ? nativeViews.popups : service;
    }

    static void forget(Activity activity) {
        synchronized (DELEGATES) {
            DELEGATES.remove(activity);
        }
    }

    /** Starts the app, which draws in the whole window. The activity sets no content of its own. */
    public void onCreate(Bundle state) {
        synchronized (DELEGATES) {
            DELEGATES.put(activity, this);
        }
        if (state != null) {
            requests.restore(state);
        }
        setDevelopmentEnvironment(activity.getIntent());
        AppManifest.loadLibrary(activity);
        runsOnMainThread |= AppManifest.asksForMainThread(activity);
        app = new Native(activity, this,
                state == null ? null : state.getByteArray(ActivityWatcher.SAVED_STATE),
                runsOnMainThread);
        links = new Links(app);
        if (state == null) {
            links.open(linkOf(activity.getIntent()));
        } else {
            links.await(state.getString(AWAITED_LINK));
        }
        preferences = new UserPreferences(activity, asyncHandler, this::reportConfiguration);
        reportConfiguration();
        if (!runsOnMainThread) {
            AppThread.run(app);
        }
        takeWindow();
        addViews();
        ActivityWatcher.watch(activity, this, app, nativeViews);
        if (runsOnMainThread) {
            app.run();
        }
    }

    // The activity may be dark or light by a choice of the app, which would then follow itself.
    void reportConfiguration() {
        Configuration configuration = activity.getResources().getConfiguration();
        boolean isSystemDark = Resources.getSystem().getConfiguration().isNightModeActive();
        app.configurationChanged(configuration.densityDpi, isSystemDark, configuration.fontScale);
        app.preferencesChanged(UserPreferences.addedWeight(configuration),
                preferences.removesAnimations(), preferences.hasMoreContrast());
    }

    void forgetPreferences() {
        preferences.close();
    }

    void restartReplacedApp() {
        if (app.wasReplaced()) {
            editor.stop();
            loupe.hide();
            nativeViews.removeAll();
            setCanGoBack(false);
            app.run();
            insets.reportInsetsAtRest();
            accessView.reportState();
        }
    }

    void close() {
        activity.runOnUiThread(activity::finish);
    }

    boolean isOverAnother() {
        return !activity.isTaskRoot();
    }

    private void addViews() {
        insets = new InsetsController(
                activity, app, asyncHandler, () -> nativeViews.tellField());
        editor = new Editor(activity, app, insets);
        activity.addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        nativeViews = new NativeViews(activity, app, this::reportConfiguration);
        editor.setOnActiveChanged(nativeViews::setEditing);
        accessView = new AccessView(activity, app, editor);
        input = new InputReader(app);
        input.listenTo(accessView);
        activity.addContentView(accessView, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        loupe = new Loupe(activity.getWindow().getDecorView());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backGesture = BackGesture.forNavigation(activity, app);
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
    // The flag is for the dialogs of the activity. The window itself has no views to draw.
    @SuppressWarnings("deprecation")
    private void takeWindow() {
        Window window = activity.getWindow();
        surface = new WindowSurface(app, window, asyncHandler);
        window.takeSurface(surface);
        window.setFormat(PixelFormat.TRANSLUCENT);
        window.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        window.setDecorFitsSystemWindows(false);
        WindowManager.LayoutParams attributes = window.getAttributes();
        attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        window.setAttributes(attributes);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            window.setFrameRatePowerSavingsBalanced(false);
        }
    }

    // Firebase opens the app with what the server put beside a notification. The list of the apps that
    // were open has the first intent of each, whose link was opened long ago.
    private static String linkOf(Intent intent) {
        boolean isOld = intent == null
                || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0;
        if (isOld) {
            return null;
        }
        return Intent.ACTION_VIEW.equals(intent.getAction())
                ? intent.getDataString() : intent.getStringExtra(LINK_BESIDE_A_NOTIFICATION);
    }

    public void onNewIntent(Intent intent) {
        activity.setIntent(intent);
        links.open(linkOf(intent));
    }

    public void onActivityResult(int code, int result, Intent data) {
        requests.finish(code, result, data);
    }

    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        requests.answerPermissions(code, names, answers);
    }

    /**
     * Gives the links with this scheme to the consumer instead of the app, until that is stopped. With an ask,
     * one that comes only to the next process waits there until it is asked for again.
     */
    public void interceptLinks(String scheme, KeptAsk ask, Consumer<String> onLink) {
        links.intercept(scheme, ask, onLink);
    }

    /** Opens the app with the links again, unless others intercept them by now. */
    public void stopInterceptingLinks(Consumer<String> onLink) {
        links.stopIntercepting(onLink);
    }

    /** Starts an activity. The result is null if it was cancelled. */
    public void startForResult(Intent intent, Consumer<Intent> onResult) {
        requests.startForResult(intent, onResult);
    }

    /**
     * Starts an activity whose result is not lost if the system ends the process meanwhile. Who asks again
     * by the same name in the next process gets it, and a new object of the class does at once. The note
     * comes with it. The ask or the class may be null.
     */
    public void startForResult(Intent intent, KeptAsk ask, String note,
            Class<? extends LateResult> late, BiConsumer<Intent, String> onResult) {
        requests.startForResult(intent, ask, note, late, onResult);
    }

    void saveRequests(Bundle state) {
        requests.save(state);
        state.putString(AWAITED_LINK, links.awaited());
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

    void windowDrawn() {
        asyncHandler.post(surface::reportDrawn);
        asyncHandler.post(preferences::listen);
        HttpClient.prepare(activity.getApplicationContext());
    }

    void startEditing(String text, int anchor, int cursor, int inputType, int action,
            boolean editable, boolean hasStyles, int field, int number) {
        activity.runOnUiThread(() -> {
            editor.setHasStyles(hasStyles);
            editor.fillable.enter(field);
            editor.start(text, anchor, cursor, inputType, action, editable, number);
        });
    }

    void showFields(int[] numbers, String[] texts) {
        activity.runOnUiThread(() -> editor.fillable.show(numbers, texts));
    }

    void moveField(int number, int left, int top, int right, int bottom) {
        Rect place = new Rect(left, top, right, bottom);
        activity.runOnUiThread(() -> editor.fillable.move(number, place));
    }

    void saveFields() {
        activity.runOnUiThread(() -> editor.fillable.save());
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

    String givenValue() {
        return around.given();
    }

    void followValue(Consumer<Object> onGiven) {
        around.follow(onGiven);
    }

    boolean answer(String json) {
        Consumer<Object> onAnswer = around.onAnswer();
        return onAnswer != null && asyncHandler.post(() -> onAnswer.accept(Around.read(json)));
    }

    void performHaptic(int constant) {
        activity.runOnUiThread(
                () -> activity.getWindow().getDecorView().performHapticFeedback(constant));
    }

    void announce(String text) {
        activity.runOnUiThread(
                () -> activity.getWindow().getDecorView().announceForAccessibility(text));
    }

    boolean isExploredByTouch() {
        return accessView.isExploredByTouch();
    }

    void setBarsHidden(boolean areHidden) {
        activity.runOnUiThread(() -> insets.setBarsHidden(areHidden));
    }

    String takeFirstLink() {
        return links.takeFirst();
    }

    int[] expectedWindow() {
        return InsetsController.expectedWindow(
                activity.getWindowManager().getCurrentWindowMetrics());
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
    void setAppearance(boolean isDark) {
        asyncHandler.post(() -> {
            onAppearanceChanged.accept(isDark);
            nativeViews.dispatchConfiguration();
            this.isDark = isDark;
            updateBarIcons();
        });
    }

    void setBarIcons(int top, int bottom) {
        activity.runOnUiThread(() -> {
            topIcons = top;
            bottomIcons = bottom;
            updateBarIcons();
        });
    }

    private void updateBarIcons() {
        Window window = activity.getWindow();
        WindowInsetsController bars = window.getInsetsController();
        if (bars != null) {
            int status = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS;
            int buttons = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            bars.setSystemBarsAppearance((areDark(topIcons) ? status : 0)
                    | (areDark(bottomIcons) ? buttons : 0), status | buttons);
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            forgetIconsOfTheme(window.getDecorView());
        }
    }

    // Android 11 has dark icons as long as the theme of the start asks for them.
    @SuppressWarnings("deprecation")
    private static void forgetIconsOfTheme(View decor) {
        decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                & ~(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR));
    }

    private boolean areDark(int icons) {
        switch (icons) {
            case LIGHT_ICONS:
                return false;
            case DARK_ICONS:
                return true;
            default:
                return !isDark;
        }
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
    void goBack() {
        if (!input.goBack()) {
            activity.onBackPressed();
        }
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
