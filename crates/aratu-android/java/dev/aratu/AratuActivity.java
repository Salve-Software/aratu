package dev.aratu;

import android.app.NativeActivity;
import android.content.Intent;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.HapticFeedbackConstants;
import android.view.SurfaceHolder;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsetsController;
import android.view.WindowManager;

/**
 * The activity an app runs in. The native library draws and takes touches and keys; this hears
 * what only Java can, the edges of the window and the input method, and passes it on.
 *
 * <p>Native code calls {@link #connect} once the methods of {@link Native} are registered; nothing
 * is passed before that.
 */
public final class AratuActivity extends NativeActivity {
    /** How long a window waits at most for its first frame before it says it was drawn anyway. */
    private static final long FIRST_FRAME = 2000;

    /** What is posted here does not wait for the views to be laid out. */
    private final Handler ahead = Handler.createAsync(Looper.getMainLooper());
    private Edges edges;
    private Editor editor;
    private NativeViews nativeViews;
    private Reader reader;
    private Loupe loupe;
    private BackGesture back;
    private boolean connected;
    /** What tells the system the window was drawn, held until its first frame is on the screen. */
    private Runnable drawn;
    private boolean shown;
    /** The link the app was started with, read by the native code as it starts. */
    private volatile String link;

    @Override
    protected void onCreate(Bundle state) {
        link = state == null ? linkIn(getIntent()) : null;
        super.onCreate(state);
        takeWholeScreen();
        edges = new Edges(this, ahead);
        editor = new Editor(this, edges);
        addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        nativeViews = new NativeViews(this);
        reader = new Reader(this, editor);
        addContentView(reader, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        loupe = new Loupe(getWindow().getDecorView());
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            back = BackGesture.inside(this);
        }
    }

    /** Targets below 35 keep the window off the system bars and the cutout unless told not to. */
    @SuppressWarnings("deprecation")
    private void takeWholeScreen() {
        getWindow().setDecorFitsSystemWindows(false);
        // Only what is drawn says if something shows through: another format is another surface.
        getWindow().setFormat(PixelFormat.TRANSLUCENT);
        WindowManager.LayoutParams window = getWindow().getAttributes();
        window.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        getWindow().setAttributes(window);
    }

    /** The link an intent opens the app with, or null when it is for something else. */
    private static String linkIn(Intent intent) {
        boolean opens = intent != null && Intent.ACTION_VIEW.equals(intent.getAction());
        return opens ? intent.getDataString() : null;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        String next = linkIn(intent);
        if (next != null && connected) {
            Native.opened(next);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) {
            nativeViews.hasKeys();
        }
    }

    /** The system wants memory back, from an app out of sight or from all as it runs short. */
    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (connected && level >= TRIM_MEMORY_RUNNING_LOW) {
            Native.shortOfMemory();
        }
    }

    /** A new surface has nothing on it until native code shows a frame. */
    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        shown = false;
        super.surfaceCreated(holder);
    }

    /**
     * The window counts as drawn once its first frame is on the screen, so that what the system
     * shows while an app starts or comes back stays until then, and not an empty window.
     */
    @Override
    public void surfaceRedrawNeededAsync(SurfaceHolder holder, Runnable finished) {
        surfaceRedrawNeeded(holder);
        if (shown) {
            finished.run();
            return;
        }
        drawn = finished;
        ahead.postDelayed(this::sayDrawn, FIRST_FRAME);
    }

    private void sayDrawn() {
        Runnable told = drawn;
        drawn = null;
        if (told != null) {
            told.run();
        }
    }

    // Called by native code, from its own thread.

    void connect() {
        runOnUiThread(() -> {
            connected = true;
            edges.connect();
            reader.listen();
        });
    }

    void edit(String content, int anchor, int cursor, int kind, boolean writes) {
        runOnUiThread(() -> editor.hold(content, anchor, cursor, kind, writes));
    }

    void stopEditing() {
        runOnUiThread(() -> editor.release());
    }

    void showKeyboard() {
        runOnUiThread(() -> editor.showKeyboard());
    }

    void showMenu(int left, int top, int right, int bottom) {
        runOnUiThread(() -> editor.menu.show(new Rect(left, top, right, bottom)));
    }

    void hideMenu() {
        runOnUiThread(() -> editor.menu.hide());
    }

    void showItems(int[] facts, String[] words, boolean screen) {
        runOnUiThread(() -> reader.show(facts, words, screen));
    }

    void moveKeyboard(int covered, float done, boolean over) {
        ahead.post(() -> edges.moveKeyboard(covered, done, over));
    }

    void showLoupe(float x, float y) {
        runOnUiThread(() -> loupe.show(x, y));
    }

    void hideLoupe() {
        runOnUiThread(() -> loupe.hide());
    }

    void buzz() {
        runOnUiThread(() -> getWindow().getDecorView()
                .performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
    }

    /** The link the app was started with, or null. */
    String link() {
        return link;
    }

    /** How much larger than written the user asks text to be. */
    float fontScale() {
        return getResources().getConfiguration().fontScale;
    }

    void setDarkIcons(boolean dark) {
        runOnUiThread(() -> {
            WindowInsetsController bars = getWindow().getInsetsController();
            int icons = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (bars != null) {
                bars.setSystemBarsAppearance(dark ? icons : 0, icons);
            }
        });
    }

    void setGoesBack(boolean goes) {
        runOnUiThread(() -> {
            if (back != null) {
                back.hear(goes);
            }
        });
    }

    @SuppressWarnings("deprecation")
    void leave() {
        runOnUiThread(() -> super.onBackPressed());
    }

    /** Has native code run something on the thread of the views. */
    void post(long task) {
        ahead.post(() -> Native.run(this, task));
    }

    /** On the thread of the views, as all that makes them. */
    void addNativeView(int number, long serial, View view) {
        nativeViews.bring(number, serial, view);
    }

    void removeNativeView(int number) {
        ahead.post(() -> nativeViews.leave(number));
    }

    void placeNativeViews(int[] facts) {
        nativeViews.place(facts);
    }

    void setTouchOpenings(int[] facts) {
        ahead.post(() -> nativeViews.open(facts));
    }

    void touchNativeView(int number, long began, long now, int action, int[] ids, float[] told,
            int device, int source) {
        nativeViews.touch(number, began, now, action, ids, told, device, source);
    }

    void shownFirstFrame() {
        ahead.post(() -> {
            shown = true;
            sayDrawn();
        });
    }
}
