package dev.aratu;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.ActionMode;
import android.view.Choreographer;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import android.view.ViewGroup;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsAnimationControlListener;
import android.view.WindowInsetsAnimationController;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityManager.AccessibilityStateChangeListener;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityNodeInfo.CollectionInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.animation.AnimationUtils;
import android.view.animation.Interpolator;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Magnifier;
import android.window.BackEvent;
import android.window.OnBackAnimationCallback;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.text.BreakIterator;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * The activity an app runs in. The native library draws and takes touches and keys; this hears
 * what only Java can, the edges of the window and the input method, and passes it on.
 *
 * <p>Native code calls {@link #connect} once its side of the natives is registered; nothing is
 * passed before that.
 */
public final class AratuActivity extends NativeActivity {
    private static final int COVERING = WindowInsets.Type.systemBars()
            | WindowInsets.Type.displayCutout()
            | WindowInsets.Type.ime();

    /** How long a keyboard the app leads takes, in milliseconds, and how: as one of the system. */
    private static final long GOES = 285;
    private static final Interpolator GOING = new PathInterpolator(0.2f, 0, 0, 1);
    /** How long all stands still at most until there is a keyboard again, on a way to nowhere. */
    private static final long PATIENCE = 3000;
    /** How long a window waits at most for its first frame before it says it was drawn anyway. */
    private static final long FIRST_FRAME = 2000;
    private static final int NOWHERE = -1;

    /** What is posted here does not wait for the views to be laid out. */
    private final Handler ahead = Handler.createAsync(Looper.getMainLooper());
    private Editor editor;
    private Reader reader;
    private Magnifier loupe;
    private Insets edges = Insets.NONE;
    private Hand hand;
    private final List<WindowInsetsAnimation> moving = new ArrayList<>();
    private boolean connected;
    private boolean hasKeyboard;
    private BackGesture inside;
    private BackGesture ofKeyboard;
    /** What tells the system the window was drawn, held until its first frame is on the screen. */
    private Runnable drawn;
    private boolean shown;
    private Guests guests;
    /** The link the app was started with, read by the native code as it starts. */
    private volatile String link;

    /** Targets below 35 keep the window off the system bars and the cutout unless told not to. */
    @SuppressWarnings("deprecation")
    @Override
    protected void onCreate(Bundle state) {
        link = state == null ? linkIn(getIntent()) : null;
        super.onCreate(state);
        editor = new Editor(this);
        addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        guests = new Guests(this);
        reader = new Reader(this, editor);
        addContentView(reader, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            int over = OnBackInvokedDispatcher.PRIORITY_OVERLAY;
            ofKeyboard = new BackGesture(this, over, () -> lead(false));
            int plain = OnBackInvokedDispatcher.PRIORITY_DEFAULT;
            OnBackInvokedCallback back = AratuActivity::wentBack;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                back = new Previewed();
            }
            inside = new BackGesture(this, plain, back);
        }
        getWindow().setDecorFitsSystemWindows(false);
        // Only what is drawn says if something shows through: another format is another surface.
        getWindow().setFormat(PixelFormat.TRANSLUCENT);
        WindowManager.LayoutParams window = getWindow().getAttributes();
        window.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        getWindow().setAttributes(window);
        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            edges = insets.getInsets(COVERING);
            hasKeyboard = insets.isVisible(WindowInsets.Type.ime());
            if (ofKeyboard != null) {
                ofKeyboard.hear(hasKeyboard);
            }
            tellEdgesAtRest();
            return view.onApplyWindowInsets(insets);
        });
        decor.setWindowInsetsAnimationCallback(new Following());
        getWindow().getInsetsController().addOnControllableInsetsChangedListener((bars, types) -> {
            if (hand != null) {
                hand.hearControls();
            }
        });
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
            opened(next);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) {
            guests.hasKeys();
        }
    }

    /** The system wants memory back, from an app out of sight or from all as it runs short. */
    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (connected && level >= TRIM_MEMORY_RUNNING_LOW) {
            shortOfMemory();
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

    /**
     * Follows the keyboard and the bars as they slide: the final edges come before the
     * animation, so while one runs only its frames are told, and the final ones at its end. The
     * whole way of the keyboard is told as it sets off, for a frame to be drawn before the
     * keyboard is where the frame makes room for it, and shown as it gets there.
     */
    private final class Following extends WindowInsetsAnimation.Callback {
        private WindowInsetsAnimation keyboard;
        private boolean timed;
        private int from;
        private int to;

        Following() {
            super(DISPATCH_MODE_CONTINUE_ON_SUBTREE);
        }

        @Override
        public void onPrepare(WindowInsetsAnimation animation) {
            if ((animation.getTypeMask() & COVERING) != 0) {
                moving.removeIf(other -> (other.getTypeMask() & animation.getTypeMask()) != 0);
                moving.add(animation);
            }
        }

        @Override
        public WindowInsetsAnimation.Bounds onStart(
                WindowInsetsAnimation animation, WindowInsetsAnimation.Bounds bounds) {
            boolean goes = (animation.getTypeMask() & WindowInsets.Type.ime()) != 0;
            if (connected && goes && animation.getDurationMillis() > 0) {
                boolean comes = edges.bottom > barsBelow();
                int least = bounds.getLowerBound().bottom;
                int most = bounds.getUpperBound().bottom;
                keyboard = animation;
                timed = false;
                from = comes ? least : most;
                to = comes ? most : least;
                tell(AnimationUtils.currentAnimationTimeMillis() + period() / 1_000_000);
            }
            return bounds;
        }

        /** The first frame of an animation sets its clock, so when it began is known after it. */
        private void tell(long began) {
            tellWay(from, to, began, keyboard.getDurationMillis(), keyboard.getInterpolator());
        }

        @Override
        public WindowInsets onProgress(WindowInsets insets, List<WindowInsetsAnimation> running) {
            if (keyboard != null) {
                long now = AnimationUtils.currentAnimationTimeMillis();
                float gone = keyboard.getFraction();
                if (!timed && gone > 0) {
                    timed = true;
                    tell(now - Math.round((double) gone * keyboard.getDurationMillis()));
                }
                showFrame(now * 1_000_000);
            } else if (connected && hand == null && !moving.isEmpty()) {
                Insets now = insets.getInsets(COVERING);
                edgesChanged(now.left, now.top, now.right, now.bottom);
            }
            return insets;
        }

        @Override
        public void onEnd(WindowInsetsAnimation animation) {
            if (animation == keyboard) {
                keyboard = null;
            }
            if (moving.remove(animation)) {
                ahead.post(AratuActivity.this::tellEdgesAtRest);
            }
        }
    }

    /** What the bar under the keyboard covers. */
    private int barsBelow() {
        WindowInsets now = getWindow().getDecorView().getRootWindowInsets();
        int others = COVERING & ~WindowInsets.Type.ime();
        return now == null ? 0 : now.getInsets(others).bottom;
    }

    /** Nanoseconds from one refresh of the display to the next. */
    private long period() {
        return (long) (1e9 / (getDisplay() == null ? 60 : getDisplay().getRefreshRate()));
    }

    /** Tells the way of the keyboard: from when, in milliseconds, or as the app leads it if 0. */
    private void tellWay(int from, int to, long began, long lasts, Interpolator interpolator) {
        float[] curve = new float[129];
        for (int step = 0; step < curve.length; step++) {
            float part = (float) step / (curve.length - 1);
            curve[step] = interpolator == null ? part : interpolator.getInterpolation(part);
        }
        long[] times = {began * 1_000_000, lasts * 1_000_000, period()};
        edgesSlide(new int[] {from, to, barsBelow()}, times, curve);
    }

    /**
     * The keyboard in the hands of the app, which takes it on as the frames that make room for it
     * are ready: however long one takes, neither goes without the other.
     */
    private final class Hand implements WindowInsetsAnimationControlListener {
        private final boolean up;
        private boolean shows;
        private boolean goes;
        private int at;
        private WindowInsetsAnimationController controller;

        Hand(boolean shows) {
            this.up = !shows;
            this.shows = shows;
        }

        void take() {
            controller = null;
            getWindow().getInsetsController().controlWindowInsetsAnimation(
                    WindowInsets.Type.ime(), -1, null, null, this);
        }

        @Override
        public void onReady(WindowInsetsAnimationController controller, int types) {
            this.controller = controller;
            at = goes ? at : covered(up);
            if (goes || (connected && at != covered(shows))) {
                go();
            } else {
                finish();
            }
        }

        /** What the keyboard covers when it is up or not. */
        private int covered(boolean up) {
            WindowInsetsAnimationController held = controller;
            return (up ? held.getShownStateInsets() : held.getHiddenStateInsets()).bottom;
        }

        /** The frames may be ahead of the keyboard, so it is for them to end even where it is. */
        private void go() {
            goes = true;
            tellWay(at, covered(shows), 0, GOES, GOING);
        }

        /** The edges heard before are those of what was asked at first, and it may have turned. */
        private void finish() {
            int below = Math.max(covered(shows), barsBelow());
            edges = Insets.of(edges.left, edges.top, edges.right, below);
            controller.finish(shows);
        }

        /** Takes the keyboard back from where it is, or has it come after all. */
        void turn(boolean shows) {
            if (this.shows != shows) {
                this.shows = shows;
                if (controller != null) {
                    go();
                }
            }
        }

        /**
         * The system lets go of a keyboard half a second after it was hidden, even of one that is
         * coming again by then: all stands still until there is another to take.
         */
        void hearControls() {
            if (controller != null && shows && !hasKeyboard) {
                tellWay(at, NOWHERE, 0, PATIENCE, GOING);
                take();
            }
        }

        /**
         * Shows the frame with the keyboard where it makes room for it. The end of a way that was
         * turned meanwhile is not the end.
         */
        void move(int covered, float done, boolean over) {
            showFrame(0);
            if (controller == null || !controller.isReady()) {
                return;
            }
            at = covered;
            controller.setInsetsAndAlpha(Insets.of(0, 0, 0, covered), 1, done);
            if (over && covered == covered(shows)) {
                finish();
            }
        }

        @Override
        public void onFinished(WindowInsetsAnimationController controller) {
            letGo(controller);
        }

        /** The system took the keyboard back, or never gave it: then it is for it to move. */
        @Override
        public void onCancelled(WindowInsetsAnimationController controller) {
            if (letGo(controller) && controller == null) {
                ask(shows);
            }
        }

        /** What ends may be a hold that the app has given up for another. */
        private boolean letGo(WindowInsetsAnimationController ended) {
            boolean held = hand == this && ended == controller;
            if (held) {
                hand = null;
                ahead.post(AratuActivity.this::tellEdgesAtRest);
            }
            return held;
        }
    }

    /** Has the keyboard come or go, led by the app if the system lets it. */
    private void lead(boolean shows) {
        WindowInsets now = getWindow().getDecorView().getRootWindowInsets();
        WindowInsetsController bars = getWindow().getInsetsController();
        if (hand != null) {
            hand.turn(shows);
        } else if (bars == null || now == null
                || now.isVisible(WindowInsets.Type.ime()) == shows) {
            ask(shows);
        } else {
            hand = new Hand(shows);
            hand.take();
        }
    }

    private void ask(boolean shows) {
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars != null && shows) {
            bars.show(WindowInsets.Type.ime());
        } else if (bars != null) {
            bars.hide(WindowInsets.Type.ime());
        }
    }

    /**
     * Not while something moves or the app has the keyboard: what is heard then is where they end,
     * and an animation that takes over only begins as the one before ends.
     */
    private void tellEdgesAtRest() {
        if (connected && hand == null && moving.isEmpty()) {
            edgesChanged(edges.left, edges.top, edges.right, edges.bottom);
        }
    }

    // Called by native code, from its own thread.

    void connect() {
        runOnUiThread(() -> {
            connected = true;
            tellEdgesAtRest();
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
        ahead.post(() -> {
            if (hand != null) {
                hand.move(covered, done, over);
            } else {
                showFrame(0);
            }
        });
    }

    void showLoupe(float x, float y) {
        runOnUiThread(() -> {
            if (loupe == null) {
                loupe = new Magnifier.Builder(getWindow().getDecorView()).build();
                Choreographer.getInstance().postFrameCallback(this::refreshLoupe);
            }
            loupe.show(x, y);
        });
    }

    /** The loupe copies what the window shows, which comes a frame or two after it is moved. */
    private void refreshLoupe(long time) {
        if (loupe != null) {
            loupe.update();
            Choreographer.getInstance().postFrameCallback(this::refreshLoupe);
        }
    }

    void hideLoupe() {
        runOnUiThread(() -> {
            if (loupe != null) {
                loupe.dismiss();
                loupe = null;
            }
        });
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
            if (inside != null) {
                inside.hear(goes);
            }
        });
    }

    @SuppressWarnings("deprecation")
    void leave() {
        runOnUiThread(() -> super.onBackPressed());
    }

    /** Has native code run something on the thread of the views. */
    void post(long task) {
        ahead.post(() -> run(this, task));
    }

    /** On the thread of the views, as all that makes them. */
    void bringGuest(int number, long serial, View view) {
        guests.bring(number, serial, view);
    }

    void leaveGuest(int number) {
        ahead.post(() -> guests.leave(number));
    }

    void placeGuests(int[] facts) {
        guests.place(facts);
    }

    void openGuests(int[] facts) {
        ahead.post(() -> guests.open(facts));
    }

    void touchGuest(int number, long began, long now, int action, int[] ids, float[] told,
            int device, int source) {
        guests.touch(number, began, now, action, ids, told, device, source);
    }

    void shownFirstFrame() {
        ahead.post(() -> {
            shown = true;
            sayDrawn();
        });
    }

    /**
     * Hears the back gesture only while it leads somewhere in the app, so that otherwise the
     * system shows where it leaves to; and ahead of the input method while there is a keyboard,
     * for the app to lead it away. Apart from the activity for systems before 33, which have
     * neither class.
     */
    private static final class BackGesture {
        private final OnBackInvokedDispatcher gestures;
        private final OnBackInvokedCallback heard;
        private final int priority;
        private boolean hears;

        BackGesture(Activity activity, int priority, OnBackInvokedCallback heard) {
            this.gestures = activity.getOnBackInvokedDispatcher();
            this.heard = heard;
            this.priority = priority;
        }

        void hear(boolean on) {
            if (on && !hears) {
                gestures.registerOnBackInvokedCallback(priority, heard);
            } else if (!on && hears) {
                gestures.unregisterOnBackInvokedCallback(heard);
            }
            hears = on;
        }
    }

    /**
     * Tells the app how far the back gesture went before it goes back, for it to show where it
     * leads; from 34, which tells its progress.
     */
    private static final class Previewed implements OnBackAnimationCallback {
        @Override
        public void onBackStarted(BackEvent event) {
            backStarted();
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            backMoved(event.getProgress());
        }

        @Override
        public void onBackCancelled() {
            backCancelled();
        }

        @Override
        public void onBackInvoked() {
            wentBack();
        }
    }

    // Registered by native code before it calls `connect`.

    private static native void edgesSlide(int[] ends, long[] times, float[] curve);

    private static native void showFrame(long refresh);

    private static native void edgesChanged(int left, int top, int right, int bottom);

    private static native void edited(
            String content, int anchor, int cursor, int composingFrom, int composingTo);

    private static native void submitted();

    private static native void wentBack();

    private static native void backStarted();

    private static native void backMoved(float progress);

    private static native void backCancelled();

    private static native void shortOfMemory();

    private static native void menuClosed();

    private static native void reading(boolean on);

    private static native void asked(int number, int action, String text);

    private static native void marked(int number, int color, int width);

    private static native void opened(String link);

    private static native void run(Object activity, long task);

    static native void guestDrew(long serial);

    /**
     * An invisible text field the input method writes into. The native field the user sees
     * mirrors it: each change is passed on whole, and a change made there replaces it whole.
     */
    private final class Editor extends View {
        private final Editable content = Editable.Factory.getInstance().newEditable("");
        private final TextMenu menu = new TextMenu(this);
        private boolean holding;
        private int kind = InputType.TYPE_CLASS_TEXT;
        private boolean writes = true;
        private String told = "";
        private int toldAnchor;
        private int toldCursor;
        private int toldFrom = -1;
        private int toldTo = -1;
        private AccessibilityNodeProvider seen;

        Editor(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        /** To a service, what has the focus is the field the user sees, and not this. */
        @Override
        public AccessibilityNodeProvider getAccessibilityNodeProvider() {
            return new AccessibilityNodeProvider() {
                @Override
                public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
                    AccessibilityNodeInfo node = new AccessibilityNodeInfo(Editor.this);
                    onInitializeAccessibilityNodeInfo(node);
                    return node;
                }

                @Override
                public AccessibilityNodeInfo findFocus(int focus) {
                    return seen.findFocus(focus);
                }
            };
        }

        private InputMethodManager methods() {
            return getContext().getSystemService(InputMethodManager.class);
        }

        /** Whether Enter breaks the line rather than sending what was written. */
        boolean hasLines() {
            return (kind & InputType.TYPE_MASK_CLASS) == InputType.TYPE_CLASS_TEXT
                    && (kind & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
        }

        /** Whether the field takes writing; one that does not is only selected and copied. */
        boolean writes() {
            return writes;
        }

        boolean isSecret() {
            int variation = kind & (InputType.TYPE_MASK_CLASS | InputType.TYPE_MASK_VARIATION);
            return variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD)
                    || variation == (InputType.TYPE_CLASS_NUMBER
                            | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        }

        int start() {
            return Math.min(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
        }

        int end() {
            return Math.max(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
        }

        int anchor() {
            return Math.max(0, Selection.getSelectionStart(content));
        }

        int cursor() {
            return Math.max(0, Selection.getSelectionEnd(content));
        }

        /** Selects from one place to another, and passes it on. */
        void select(int anchor, int cursor) {
            BaseInputConnection.removeComposingSpans(content);
            Selection.setSelection(content, within(anchor), within(cursor));
            report();
        }

        private ClipboardManager clips() {
            return getContext().getSystemService(ClipboardManager.class);
        }

        /** Whether something can be done now with what is selected, by the id the system gives it. */
        boolean can(int id) {
            boolean selects = holding && start() < end();
            if (id == android.R.id.copy) {
                return selects && !isSecret();
            } else if (id == android.R.id.cut) {
                return selects && !isSecret() && writes();
            } else if (id == android.R.id.paste) {
                ClipDescription clip = clips().getPrimaryClipDescription();
                return holding && writes() && clip != null && clip.hasMimeType("text/*");
            }
            return id == android.R.id.selectAll && holding && end() - start() < content.length();
        }

        /** Does it, as the menu or the keyboard ask, and passes on what it left. */
        boolean act(int id) {
            if (!can(id)) {
                return false;
            }
            int from = start();
            int to = end();
            if (id == android.R.id.selectAll) {
                Selection.selectAll(content);
            } else if (id == android.R.id.paste) {
                ClipData clip = clips().getPrimaryClip();
                if (clip == null || clip.getItemCount() == 0) {
                    return false;
                }
                String pasted = clip.getItemAt(0).coerceToText(getContext()).toString();
                content.replace(from, to, pasted);
                Selection.setSelection(content, from + pasted.length());
            } else {
                String taken = content.subSequence(from, to).toString();
                clips().setPrimaryClip(ClipData.newPlainText(null, taken));
                if (id == android.R.id.cut) {
                    content.delete(from, to);
                } else {
                    Selection.setSelection(content, to);
                }
            }
            BaseInputConnection.removeComposingSpans(content);
            report();
            methods().restartInput(this);
            return true;
        }

        void hold(String text, int anchor, int cursor, int kind, boolean writes) {
            boolean rewritten =
                    !text.contentEquals(content) || kind != this.kind || writes != this.writes;
            this.kind = kind;
            this.writes = writes;
            if (rewritten) {
                content.replace(0, content.length(), text);
            }
            BaseInputConnection.removeComposingSpans(content);
            Selection.setSelection(content, within(anchor), within(cursor));
            remember();
            if (!holding) {
                holding = true;
                requestFocus();
                methods().restartInput(this);
                lead(writes());
            } else if (rewritten) {
                methods().restartInput(this);
                if (!writes()) {
                    lead(false);
                }
            } else {
                methods().updateSelection(this, toldAnchor, toldCursor, -1, -1);
            }
        }

        void release() {
            if (!holding) {
                return;
            }
            holding = false;
            menu.hide();
            clearFocus();
            content.clear();
            remember();
            lead(false);
        }

        void showKeyboard() {
            if (holding && writes()) {
                lead(true);
            }
        }

        /** Before 33 this is where going back is heard ahead of the input method. */
        @Override
        public boolean onKeyPreIme(int code, KeyEvent event) {
            if (code != KeyEvent.KEYCODE_BACK || !hasKeyboard) {
                return super.onKeyPreIme(code, event);
            }
            if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
                lead(false);
            }
            return true;
        }

        private int within(int offset) {
            return Math.max(0, Math.min(offset, content.length()));
        }

        private void remember() {
            told = content.toString();
            toldAnchor = Selection.getSelectionStart(content);
            toldCursor = Selection.getSelectionEnd(content);
            toldFrom = BaseInputConnection.getComposingSpanStart(content);
            toldTo = BaseInputConnection.getComposingSpanEnd(content);
        }

        /** Passes on what the input method changed since the last time, once. */
        void report() {
            if (!holding
                    || (content.toString().equals(told)
                            && Selection.getSelectionStart(content) == toldAnchor
                            && Selection.getSelectionEnd(content) == toldCursor
                            && BaseInputConnection.getComposingSpanStart(content) == toldFrom
                            && BaseInputConnection.getComposingSpanEnd(content) == toldTo)) {
                return;
            }
            remember();
            methods().updateSelection(this, toldAnchor, toldCursor, toldFrom, toldTo);
            edited(told, toldAnchor, toldCursor, toldFrom, toldTo);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return writes();
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            if (!writes()) {
                return null;
            }
            info.inputType = kind;
            info.imeOptions = (hasLines() ? EditorInfo.IME_FLAG_NO_ENTER_ACTION : EditorInfo.IME_ACTION_DONE)
                    | EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
            info.initialSelStart = Selection.getSelectionStart(content);
            info.initialSelEnd = Selection.getSelectionEnd(content);
            info.setInitialSurroundingText(content);
            return new Connection(this);
        }
    }

    /** Something on screen as a service reads it. The numbers are those of the shell. */
    private static final class Item {
        static final int FACTS = 14;
        static final int HEADER = 1;
        static final int BUTTON = 2;
        static final int IMAGE = 3;
        static final int FIELD = 4;
        static final int SCROLLS = 5;
        /** The longest text the system's own views give a service. */
        static final int LONGEST = 100_000;

        final int number;
        final int role;
        final int marks;
        final int inside;
        final Rect frame;
        final int scrolled;
        final int extent;
        final int anchor;
        final int cursor;
        final int rows;
        final int index;
        final String label;
        final String value;

        Item(int at, int[] facts, String[] words) {
            int first = at * FACTS;
            number = facts[first];
            role = facts[first + 1];
            marks = facts[first + 2];
            inside = facts[first + 3];
            int corner = first + 4;
            frame = new Rect(
                    facts[corner], facts[corner + 1], facts[corner + 2], facts[corner + 3]);
            scrolled = facts[first + 8];
            extent = facts[first + 9];
            anchor = facts[first + 10];
            cursor = facts[first + 11];
            rows = facts[first + 12];
            index = facts[first + 13];
            label = cut(words[at * 2]);
            value = cut(words[at * 2 + 1]);
        }

        private static String cut(String text) {
            if (text.length() <= LONGEST) {
                return text;
            }
            boolean splits = Character.isHighSurrogate(text.charAt(LONGEST - 1));
            return text.substring(0, splits ? LONGEST - 1 : LONGEST);
        }

        boolean isAcross() {
            return (marks & 1) != 0;
        }

        boolean isFocused() {
            return (marks & 2) != 0;
        }

        boolean isSecret() {
            return (marks & 4) != 0;
        }

        boolean hasLines() {
            return (marks & 8) != 0;
        }

        boolean isCheckable() {
            return (marks & 16) != 0;
        }

        boolean isChecked() {
            return (marks & 32) != 0;
        }

        boolean isOff() {
            return (marks & 64) != 0;
        }

        boolean isPicked() {
            return (marks & 128) != 0;
        }

        boolean steps() {
            return (marks & 256) != 0;
        }

        /** What a service steps through; a field's name is not in it. */
        String text() {
            return role == FIELD ? value : label;
        }

        String type() {
            if (steps()) {
                return "android.widget.SeekBar";
            }
            if (isCheckable()) {
                return "android.widget.Switch";
            }
            switch (role) {
                case BUTTON:
                    return "android.widget.Button";
                case IMAGE:
                    return "android.widget.ImageView";
                case FIELD:
                    return "android.widget.EditText";
                case SCROLLS:
                    return isAcross()
                            ? "android.widget.HorizontalScrollView"
                            : "android.widget.ScrollView";
                default:
                    return "android.widget.TextView";
            }
        }
    }

    /**
     * A view over the window that shows nothing: accessibility services find in it what native code
     * says is on screen. Nothing is said while no service is on.
     */
    private static final class Reader extends View {
        private static final int NOTHING = -2;
        private static final int ACTIVATE = 0;
        private static final int PAGE_BACK = 1;
        private static final int PAGE_ON = 2;
        private static final int REVEAL = 3;
        private static final int WRITE = 4;
        private static final int STEP_UP = 5;
        private static final int STEP_DOWN = 6;
        private static final int UNITS = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER
                | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD
                | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH;

        private final Editor editor;
        private final AccessibilityManager services;
        private final AccessibilityStateChangeListener listener = AratuActivity::reading;
        private final Nodes nodes = new Nodes();
        private Item[] items = {};
        private int read = NOTHING;
        /** Whether what was read went away with the screen it was on, for the next one to be read. */
        private boolean lost;
        private int hovered = NOTHING;
        private int stepped = NOTHING;
        private int step;

        Reader(Context context, Editor editor) {
            super(context);
            this.editor = editor;
            editor.seen = nodes;
            services = context.getSystemService(AccessibilityManager.class);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
        }

        void listen() {
            services.addAccessibilityStateChangeListener(listener);
            reading(services.isEnabled());
        }

        @Override
        protected void onDetachedFromWindow() {
            services.removeAccessibilityStateChangeListener(listener);
            super.onDetachedFromWindow();
        }

        void show(int[] facts, String[] words, boolean screen) {
            Map<Integer, Item> before = new HashMap<>();
            for (Item item : items) {
                before.put(item.number, item);
            }
            Item[] now = new Item[facts.length / Item.FACTS];
            for (int at = 0; at < now.length; at++) {
                now[at] = new Item(at, facts, words);
            }
            items = now;
            if (read != NOTHING && item(read) == null) {
                lost = true;
                read = NOTHING;
                marked(NOTHING, 0, 0);
            }
            AccessibilityEvent changed =
                    new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
            changed.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
            changed.setSource(this);
            send(changed);
            for (Item item : now) {
                follow(before.get(item.number), item);
            }
            if (screen && now.length > 0 && (read != NOTHING || lost)) {
                lost = false;
                AccessibilityEvent came =
                        new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED);
                came.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_PANE_APPEARED);
                came.setSource(this);
                send(came);
                act(now[0], AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null);
            }
        }

        /** Tells what services follow besides what is on screen: focus, scrolling and writing. */
        private void follow(Item before, Item now) {
            if (now.isFocused() && (before == null || !before.isFocused())) {
                tell(now, AccessibilityEvent.TYPE_VIEW_FOCUSED);
            } else if (now.isFocused()) {
                if (!now.value.equals(before.value)) {
                    send(written(before.value, now));
                }
                if (now.anchor != before.anchor || now.cursor != before.cursor) {
                    send(selected(now));
                }
            } else if (before != null && now.scrolled != before.scrolled) {
                AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_SCROLLED);
                event.setScrollable(true);
                if (now.isAcross()) {
                    event.setScrollX(now.scrolled);
                    event.setMaxScrollX(now.extent);
                    event.setScrollDeltaX(now.scrolled - before.scrolled);
                } else {
                    event.setScrollY(now.scrolled);
                    event.setMaxScrollY(now.extent);
                    event.setScrollDeltaY(now.scrolled - before.scrolled);
                }
                send(event);
            }
        }

        private AccessibilityEvent written(String before, Item now) {
            String text = now.value;
            int most = Math.min(before.length(), text.length());
            int from = 0;
            while (from < most && before.charAt(from) == text.charAt(from)) {
                from++;
            }
            int after = 0;
            while (after < most - from
                    && before.charAt(before.length() - 1 - after)
                            == text.charAt(text.length() - 1 - after)) {
                after++;
            }
            AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
            event.setFromIndex(from);
            event.setRemovedCount(before.length() - from - after);
            event.setAddedCount(text.length() - from - after);
            event.setBeforeText(before);
            event.getText().add(text);
            event.setPassword(now.isSecret());
            return event;
        }

        private AccessibilityEvent selected(Item item) {
            AccessibilityEvent event =
                    about(item, AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED);
            event.setFromIndex(item.anchor);
            event.setToIndex(item.cursor);
            event.setItemCount(item.value.length());
            event.getText().add(item.value);
            event.setPassword(item.isSecret());
            return event;
        }

        private Item item(int number) {
            for (Item item : items) {
                if (item.number == number) {
                    return item;
                }
            }
            return null;
        }

        private AccessibilityEvent about(Item item, int type) {
            AccessibilityEvent event = new AccessibilityEvent(type);
            event.setSource(this, item.number);
            event.setClassName(item.type());
            event.setEnabled(true);
            return event;
        }

        private void tell(Item item, int type) {
            if (item != null) {
                AccessibilityEvent event = about(item, type);
                event.getText().add(item.label);
                send(event);
            }
        }

        private void send(AccessibilityEvent event) {
            if (services.isEnabled() && getParent() != null) {
                event.setPackageName(getContext().getPackageName());
                getParent().requestSendAccessibilityEvent(this, event);
            }
        }

        /** With exploring by touch on, a finger comes as a pointer that hovers. */
        @Override
        protected boolean dispatchHoverEvent(MotionEvent event) {
            int under = NOTHING;
            if (event.getAction() != MotionEvent.ACTION_HOVER_EXIT) {
                for (Item item : items) {
                    if (item.frame.contains((int) event.getX(), (int) event.getY())) {
                        under = item.number;
                    }
                }
            }
            if (under != hovered) {
                Item before = item(hovered);
                hovered = under;
                tell(item(under), AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
                tell(before, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
            }
            return under != NOTHING || super.dispatchHoverEvent(event);
        }

        @Override
        public AccessibilityNodeProvider getAccessibilityNodeProvider() {
            return nodes;
        }

        private final class Nodes extends AccessibilityNodeProvider {
            @Override
            public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
                if (number == HOST_VIEW_ID) {
                    return whole();
                }
                Item item = item(number);
                return item == null ? null : node(item);
            }

            @Override
            public boolean performAction(int number, int action, Bundle arguments) {
                Item item = item(number);
                return item == null
                        ? performAccessibilityAction(action, arguments)
                        : act(item, action, arguments == null ? Bundle.EMPTY : arguments);
            }

            @Override
            public AccessibilityNodeInfo findFocus(int focus) {
                boolean reads = focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY;
                for (Item item : items) {
                    if (reads ? item.number == read : item.isFocused()) {
                        return node(item);
                    }
                }
                return null;
            }
        }

        private AccessibilityNodeInfo whole() {
            AccessibilityNodeInfo node = new AccessibilityNodeInfo(this);
            onInitializeAccessibilityNodeInfo(node);
            addInside(node, -1);
            return node;
        }

        private void addInside(AccessibilityNodeInfo node, int place) {
            for (Item item : items) {
                if (item.inside == place) {
                    node.addChild(this, item.number);
                }
            }
        }

        private AccessibilityNodeInfo node(Item item) {
            AccessibilityNodeInfo node = new AccessibilityNodeInfo(this, item.number);
            if (item.inside < 0) {
                node.setParent(this);
            } else {
                node.setParent(this, items[item.inside].number);
            }
            node.setPackageName(getContext().getPackageName());
            node.setClassName(item.type());
            node.setEnabled(true);
            node.setVisibleToUser(getGlobalVisibleRect(new Rect()));
            int[] corner = new int[2];
            getLocationOnScreen(corner);
            Rect frame = new Rect(item.frame);
            frame.offset(corner[0], corner[1]);
            node.setBoundsInScreen(frame);
            node.setAccessibilityFocused(item.number == read);
            node.addAction(item.number == read
                    ? AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                    : AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
            if (item.role == Item.SCROLLS) {
                describeScroll(node, item);
            } else {
                describe(node, item);
            }
            return node;
        }

        private void describeScroll(AccessibilityNodeInfo node, Item item) {
            node.setScrollable(true);
            if (item.rows >= 0) {
                node.setCollectionInfo(CollectionInfo.obtain(item.rows, 1, false));
            }
            if (item.scrolled > 0) {
                node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
                node.addAction(item.isAcross()
                        ? AccessibilityAction.ACTION_SCROLL_LEFT
                        : AccessibilityAction.ACTION_SCROLL_UP);
            }
            if (item.scrolled < item.extent) {
                node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
                node.addAction(item.isAcross()
                        ? AccessibilityAction.ACTION_SCROLL_RIGHT
                        : AccessibilityAction.ACTION_SCROLL_DOWN);
            }
            for (int at = 0; at < items.length; at++) {
                if (items[at] == item) {
                    addInside(node, at);
                }
            }
        }

        private void describe(AccessibilityNodeInfo node, Item item) {
            boolean acts = (item.role == Item.BUTTON && !item.steps() || item.role == Item.FIELD)
                    && !item.isOff();
            node.setEnabled(!item.isOff());
            node.setSelected(item.isPicked());
            if (item.index >= 0) {
                node.setCollectionItemInfo(
                        CollectionItemInfo.obtain(item.index, 1, 0, 1, false));
            }
            node.setCheckable(item.isCheckable());
            node.setChecked(item.isChecked());
            if (item.steps() && !item.isOff()) {
                node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
                node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
            }
            node.setScreenReaderFocusable(true);
            node.setHeading(item.role == Item.HEADER);
            node.setFocusable(acts);
            node.setClickable(acts);
            node.addAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN);
            if (acts) {
                node.addAction(AccessibilityAction.ACTION_CLICK);
            }
            if (item.role == Item.FIELD) {
                node.setEditable(true);
                node.setFocused(item.isFocused());
                node.setPassword(item.isSecret());
                node.setMultiLine(item.hasLines());
                node.setHintText(item.label);
                node.setShowingHintText(item.value.isEmpty());
                node.setText(item.value.isEmpty() ? item.label : item.value);
                node.addAction(AccessibilityAction.ACTION_SET_TEXT);
            } else if (item.role == Item.IMAGE) {
                node.setContentDescription(item.label);
            } else {
                node.setText(item.label);
            }
            if (item.role != Item.FIELD && !item.value.isEmpty()) {
                node.setStateDescription(item.value);
            }
            if (!item.text().isEmpty()) {
                node.setMovementGranularities(UNITS);
                node.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY);
                node.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
            }
            if (item.isFocused()) {
                describeWriting(node, item);
            } else if (item.number == stepped) {
                node.setTextSelection(step, step);
            }
        }

        private void describeWriting(AccessibilityNodeInfo node, Item item) {
            node.setTextSelection(item.anchor, item.cursor);
            node.addAction(AccessibilityAction.ACTION_SET_SELECTION);
            if (editor.can(android.R.id.cut)) {
                node.addAction(AccessibilityAction.ACTION_CUT);
                node.addAction(AccessibilityAction.ACTION_COPY);
            }
            if (editor.can(android.R.id.paste)) {
                node.addAction(AccessibilityAction.ACTION_PASTE);
            }
            if (!item.hasLines()) {
                node.addAction(AccessibilityAction.ACTION_IME_ENTER);
            }
        }

        private boolean act(Item item, int action, Bundle how) {
            switch (action) {
                case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                    Item before = item(read);
                    read = item.number;
                    lost = false;
                    mark(item);
                    tell(before, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                    tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
                    return true;
                case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                    if (read == item.number) {
                        read = NOTHING;
                        marked(item.number, 0, 0);
                    }
                    tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                    return true;
                case AccessibilityNodeInfo.ACTION_CLICK:
                    asked(item.number, ACTIVATE, "");
                    tell(item, AccessibilityEvent.TYPE_VIEW_CLICKED);
                    return true;
                case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD:
                case android.R.id.accessibilityActionScrollUp:
                case android.R.id.accessibilityActionScrollLeft:
                    asked(item.number, item.steps() ? STEP_DOWN : PAGE_BACK, "");
                    return true;
                case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD:
                case android.R.id.accessibilityActionScrollDown:
                case android.R.id.accessibilityActionScrollRight:
                    asked(item.number, item.steps() ? STEP_UP : PAGE_ON, "");
                    return true;
                case android.R.id.accessibilityActionShowOnScreen:
                    asked(item.number, REVEAL, "");
                    return true;
                case AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY:
                    return step(item, how, true);
                case AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY:
                    return step(item, how, false);
                default:
                    return item.role == Item.FIELD && write(item, action, how);
            }
        }

        /** The system draws no line around what is read in a surface it does not draw. */
        private void mark(Item item) {
            boolean tells = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
            float density = getResources().getDisplayMetrics().density;
            marked(
                    item.number,
                    tells ? services.getAccessibilityFocusColor() : 0xbf39b500,
                    tells ? services.getAccessibilityFocusStrokeWidth() : Math.round(4 * density));
        }

        private boolean write(Item item, int action, Bundle how) {
            if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
                CharSequence text = how.getCharSequence(
                        AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
                asked(item.number, WRITE, text == null ? "" : text.toString());
                return true;
            } else if (!item.isFocused()) {
                return false;
            }
            switch (action) {
                case AccessibilityNodeInfo.ACTION_SET_SELECTION:
                    String from = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT;
                    String to = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT;
                    int end = editor.cursor();
                    editor.select(how.getInt(from, end), how.getInt(to, end));
                    return true;
                case AccessibilityNodeInfo.ACTION_CUT:
                    return editor.act(android.R.id.cut);
                case AccessibilityNodeInfo.ACTION_COPY:
                    return editor.act(android.R.id.copy);
                case AccessibilityNodeInfo.ACTION_PASTE:
                    return editor.act(android.R.id.paste);
                case android.R.id.accessibilityActionImeEnter:
                    submitted();
                    return true;
                default:
                    return false;
            }
        }

        /** Goes over a character, a word or a paragraph of an item, which is then said. */
        private boolean step(Item item, Bundle how, boolean on) {
            String text = item.text();
            int unit = how.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT);
            int from = on ? 0 : text.length();
            if (item.isFocused()) {
                from = Math.min(editor.cursor(), text.length());
            } else if (item.number == stepped) {
                from = Math.min(step, text.length());
            }
            int[] part = part(text, unit, from, on);
            if (part == null) {
                return false;
            }
            int to = on ? part[1] : part[0];
            if (item.isFocused()) {
                boolean extend = how.getBoolean(
                        AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN);
                editor.select(extend ? editor.anchor() : to, to);
            } else {
                stepped = item.number;
                step = to;
            }
            AccessibilityEvent event = about(
                    item, AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY);
            event.getText().add(text);
            event.setFromIndex(part[0]);
            event.setToIndex(part[1]);
            event.setMovementGranularity(unit);
            event.setAction(on
                    ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                    : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
            send(event);
            return true;
        }

        /** The nearest character, word or paragraph of a text after a place in it, or before. */
        private static int[] part(String text, int unit, int from, boolean on) {
            if (unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH) {
                return paragraph(text, from, on);
            }
            boolean words = unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
            BreakIterator breaks = words
                    ? BreakIterator.getWordInstance()
                    : BreakIterator.getCharacterInstance();
            breaks.setText(text);
            int near = from;
            while (near != (on ? text.length() : 0)) {
                int far = on ? breaks.following(near) : breaks.preceding(near);
                int start = Math.min(near, far);
                int end = Math.max(near, far);
                if (!words || isWord(text, start, end)) {
                    return new int[] {start, end};
                }
                near = far;
            }
            return null;
        }

        private static boolean isWord(String text, int start, int end) {
            return text.substring(start, end).codePoints().anyMatch(Character::isLetterOrDigit);
        }

        private static int[] paragraph(String text, int from, boolean on) {
            int near = from;
            if (on) {
                while (near < text.length() && text.charAt(near) == '\n') {
                    near++;
                }
                int end = text.indexOf('\n', near);
                return near == text.length() ? null
                        : new int[] {near, end < 0 ? text.length() : end};
            }
            while (near > 0 && text.charAt(near - 1) == '\n') {
                near--;
            }
            return near == 0 ? null : new int[] {text.lastIndexOf('\n', near - 1) + 1, near};
        }
    }

    /** The system's floating menu over what is selected in the editor. */
    private final class TextMenu extends ActionMode.Callback2 {
        private final Editor field;
        private final Rect area = new Rect();
        private ActionMode shown;

        TextMenu(Editor field) {
            this.field = field;
        }

        void show(Rect where) {
            area.set(where);
            if (shown == null) {
                shown = getWindow().getDecorView().startActionMode(this, ActionMode.TYPE_FLOATING);
            } else {
                shown.invalidate();
                shown.invalidateContentRect();
            }
        }

        void hide() {
            ActionMode going = shown;
            shown = null;
            if (going != null) {
                going.finish();
            }
        }

        @Override
        public boolean onCreateActionMode(ActionMode mode, Menu menu) {
            return onPrepareActionMode(mode, menu);
        }

        @Override
        public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
            menu.clear();
            offer(menu, android.R.id.cut, android.R.string.cut);
            offer(menu, android.R.id.copy, android.R.string.copy);
            offer(menu, android.R.id.paste, android.R.string.paste);
            offer(menu, android.R.id.selectAll, android.R.string.selectAll);
            return menu.size() > 0;
        }

        private void offer(Menu menu, int id, int title) {
            if (field.can(id)) {
                menu.add(Menu.NONE, id, menu.size(), title)
                        .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
            }
        }

        @Override
        public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
            return field.act(item.getItemId());
        }

        @Override
        public void onGetContentRect(ActionMode mode, View view, Rect rect) {
            rect.set(area);
        }

        @Override
        public void onDestroyActionMode(ActionMode mode) {
            if (shown == mode) {
                shown = null;
                menuClosed();
            }
        }
    }

    /** The input method's end of the editor; it reports once per batch of edits. */
    private final class Connection extends BaseInputConnection {
        private final Editor field;
        private int batches;

        Connection(Editor field) {
            super(field, true);
            this.field = field;
        }

        @Override
        public Editable getEditable() {
            return field.content;
        }

        @Override
        public boolean beginBatchEdit() {
            batches++;
            return true;
        }

        @Override
        public boolean endBatchEdit() {
            if (batches > 0) {
                batches--;
            }
            return edited(batches > 0);
        }

        private boolean edited(boolean result) {
            if (batches == 0) {
                field.report();
            }
            return result;
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            return edited(super.commitText(text, cursor));
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            return edited(super.setComposingText(text, cursor));
        }

        @Override
        public boolean setComposingRegion(int from, int to) {
            return edited(super.setComposingRegion(from, to));
        }

        @Override
        public boolean finishComposingText() {
            return edited(super.finishComposingText());
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            return edited(super.deleteSurroundingText(before, after));
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return edited(super.deleteSurroundingTextInCodePoints(before, after));
        }

        @Override
        public boolean setSelection(int from, int to) {
            return edited(super.setSelection(from, to));
        }

        @Override
        public boolean performContextMenuAction(int id) {
            return field.act(id);
        }

        @Override
        public boolean performEditorAction(int action) {
            submitted();
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            boolean down = event.getAction() == KeyEvent.ACTION_DOWN;
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    if (down) {
                        deleteBack();
                    }
                    return true;
                case KeyEvent.KEYCODE_ENTER:
                    if (down && field.hasLines()) {
                        commitText("\n", 1);
                    } else if (down) {
                        submitted();
                    }
                    return true;
                default:
                    return super.sendKeyEvent(event);
            }
        }

        private void deleteBack() {
            int from = field.start();
            int to = field.end();
            if (from != to) {
                field.content.delete(from, to);
                edited(true);
            } else {
                deleteSurroundingTextInCodePoints(1, 0);
            }
        }
    }
}
