package dev.aratu;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.graphics.Insets;
import android.graphics.Rect;
import android.os.Build;
import android.os.Handler;
import android.view.Choreographer;
import android.view.Display;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsAnimationControlListener;
import android.view.WindowInsetsAnimationController;
import android.view.WindowInsetsController;
import android.view.WindowMetrics;
import android.view.animation.AnimationUtils;
import android.view.animation.Interpolator;
import android.view.animation.PathInterpolator;

import java.util.ArrayList;
import java.util.List;

/**
 * Reports the insets of the window, and moves the keyboard in step with the frames of the app:
 * native code gets the whole motion as it starts, and draws each frame ahead of the keyboard.
 */
final class InsetsController {
    private static final int BAR_TYPES = WindowInsets.Type.systemBars()
            | WindowInsets.Type.displayCutout();
    private static final int TRACKED_TYPES = BAR_TYPES | WindowInsets.Type.ime();
    private static final long KEYBOARD_MILLIS = 285;
    private static final Interpolator KEYBOARD_CURVE = new PathInterpolator(0.2f, 0, 0, 1);
    // The system slides the keyboard of another window than this one, and tells nobody where it is.
    private static final long SYSTEM_SHOWING_MILLIS = 275;
    private static final long SYSTEM_HIDING_MILLIS = 340;
    private static final Interpolator SYSTEM_CURVE = new PathInterpolator(0.4f, 0, 0.2f, 1);
    private static final int HELD = -1;
    private static final long DRIVEN_BY_APP = 0;
    private static final int CURVE_POINTS = 129;
    private static final int MOST_FRAMES_AHEAD = 4;

    private final Activity activity;
    private final Native app;
    private final Window window;
    private final Handler asyncHandler;
    private final Runnable tellNativeField;
    private final List<WindowInsetsAnimation> animations = new ArrayList<>();
    private final AnimationCallback heardMotions = new AnimationCallback();
    private Insets insets;
    private Insets lastSent;
    private boolean hidesBars;
    private KeyboardControl control;
    private SystemSlide systemSlide;
    private BackGesture backGesture;
    private boolean isKeyboardControllable;
    private boolean keyboardVisible;

    InsetsController(
            Activity activity, Native app, Handler asyncHandler, Runnable tellNativeField) {
        this.activity = activity;
        this.app = app;
        this.asyncHandler = asyncHandler;
        this.tellNativeField = tellNativeField;
        window = activity.getWindow();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backGesture = BackGesture.forKeyboard(activity, app, this);
        }
        window.getDecorView().setOnApplyWindowInsetsListener((view, all) -> {
            update(all);
            return view.onApplyWindowInsets(all);
        });
        window.getDecorView().setWindowInsetsAnimationCallback(heardMotions);
        window.getInsetsController().addOnControllableInsetsChangedListener((bars, types) -> {
            isKeyboardControllable = (types & WindowInsets.Type.ime()) != 0;
            if (control != null) {
                control.onControllableTypesChanged();
            }
        });
    }

    static int[] expectedWindow(WindowMetrics window) {
        Rect bounds = window.getBounds();
        Insets bars = window.getWindowInsets().getInsets(BAR_TYPES);
        return new int[] {bounds.width(), bounds.height(),
                bars.left, bars.top, bars.right, bars.bottom};
    }

    void setBarsHidden(boolean areHidden) {
        hidesBars = true;
        View decor = window.getDecorView();
        decor.setWindowInsetsAnimationCallback(null);
        moveBars(areHidden);
        decor.setWindowInsetsAnimationCallback(heardMotions);
    }

    private void moveBars(boolean areHidden) {
        WindowInsetsController bars = window.getInsetsController();
        if (bars != null && areHidden) {
            bars.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        } else if (bars != null) {
            bars.show(WindowInsets.Type.systemBars());
        }
    }

    private Insets barsAsIfShown(WindowInsets all) {
        return hidesBars
                ? all.getInsetsIgnoringVisibility(BAR_TYPES)
                : all.getInsets(BAR_TYPES);
    }

    private Insets insetsIn(WindowInsets all) {
        return Insets.max(barsAsIfShown(all), all.getInsets(WindowInsets.Type.ime()));
    }

    boolean isKeyboardVisible() {
        return control == null ? keyboardVisible : control.targetVisible;
    }

    private void updateBackGesture() {
        if (backGesture != null) {
            backGesture.setEnabled(isKeyboardVisible());
        }
    }

    void setKeyboardVisible(boolean visible) {
        WindowInsets all = window.getDecorView().getRootWindowInsets();
        if (control != null) {
            control.retarget(visible);
        } else if (!isKeyboardControllable || all == null
                || all.isVisible(WindowInsets.Type.ime()) == visible) {
            requestKeyboard(visible);
        } else {
            control = new KeyboardControl(!visible, visible);
            control.acquire();
        }
    }

    void holdKeyboard() {
        if (control == null && keyboardVisible && isKeyboardControllable) {
            control = new KeyboardControl(true, true);
            control.isHeld = true;
            control.acquire();
        }
    }

    void releaseKeyboard(boolean visible) {
        if (control != null && control.isHeld) {
            control.retarget(visible);
        }
    }

    void moveKeyboard(int inset, float progress, boolean finished) {
        if (control != null) {
            control.move(inset, progress, finished);
        } else {
            app.presentKeyboardFrame(0);
        }
    }

    private void update(WindowInsets all) {
        insets = insetsIn(all);
        keyboardVisible = all.isVisible(WindowInsets.Type.ime());
        updateBackGesture();
        slideWithSystem();
        reportInsetsAtRest();
    }

    void reportInsetsAtRest() {
        boolean isAtRest = control == null && animations.isEmpty() && systemSlide == null;
        if (insets != null && isAtRest) {
            send(insets);
        }
    }

    private void slideWithSystem() {
        boolean slides = ValueAnimator.areAnimatorsEnabled()
                && window.getCurrentFocus() instanceof NativeViewSurface;
        if (!slides || lastSent == null || control != null || !animations.isEmpty()) {
            return;
        }
        int before = keyboardIn(lastSent);
        int to = keyboardIn(insets);
        if (before != to) {
            lastSent = insets;
            systemSlide = new SystemSlide(systemSlide == null ? before : systemSlide.height(), to);
        }
    }

    private int keyboardIn(Insets insets) {
        return insets.bottom > bottomBarInset() ? insets.bottom : 0;
    }

    private void send(Insets insets) {
        tellNativeField.run();
        lastSent = insets;
        int[] sides = {insets.left, insets.top, insets.right, insets.bottom};
        app.insetsChanged(sides, bottomBarInset());
    }

    private int bottomBarInset() {
        WindowInsets all = window.getDecorView().getRootWindowInsets();
        return all == null ? 0 : barsAsIfShown(all).bottom;
    }

    private long refreshPeriodNanos() {
        Display display = activity.getDisplay();
        return (long) (1e9 / (display == null ? 60 : display.getRefreshRate()));
    }

    private void reportKeyboardMotion(
            int from, int to, long startMillis, long durationMillis, Interpolator interpolator) {
        float[] curve = new float[CURVE_POINTS];
        for (int point = 0; point < curve.length; point++) {
            float time = (float) point / (curve.length - 1);
            curve[point] = interpolator == null ? time : interpolator.getInterpolation(time);
        }
        long[] times = {startMillis * 1_000_000, durationMillis * 1_000_000, refreshPeriodNanos()};
        tellNativeField.run();
        app.keyboardMoving(new int[] {from, to, bottomBarInset()}, times, curve);
    }

    private void requestKeyboard(boolean visible) {
        View focused = window.getCurrentFocus();
        WindowInsetsController bars = focused instanceof NativeViewSurface
                ? ((NativeViewSurface) focused).keyboardController()
                : window.getInsetsController();
        if (bars != null && visible) {
            bars.show(WindowInsets.Type.ime());
        } else if (bars != null) {
            bars.hide(WindowInsets.Type.ime());
        }
    }

    private final class AnimationCallback extends WindowInsetsAnimation.Callback {
        private WindowInsetsAnimation keyboard;
        private boolean isStartExact;
        private int from;
        private int to;

        AnimationCallback() {
            super(DISPATCH_MODE_CONTINUE_ON_SUBTREE);
        }

        @Override
        public void onPrepare(WindowInsetsAnimation animation) {
            if ((animation.getTypeMask() & TRACKED_TYPES) != 0) {
                animations.removeIf(other -> (other.getTypeMask() & animation.getTypeMask()) != 0);
                animations.add(animation);
            }
        }

        @Override
        public WindowInsetsAnimation.Bounds onStart(
                WindowInsetsAnimation animation, WindowInsetsAnimation.Bounds bounds) {
            boolean movesKeyboard = (animation.getTypeMask() & WindowInsets.Type.ime()) != 0;
            if (movesKeyboard && animation.getDurationMillis() > 0) {
                boolean isShowing = insets.bottom > bottomBarInset();
                int hidden = bounds.getLowerBound().bottom;
                int shown = bounds.getUpperBound().bottom;
                keyboard = animation;
                isStartExact = false;
                from = isShowing ? hidden : shown;
                to = isShowing ? shown : hidden;
                long nextFrame = AnimationUtils.currentAnimationTimeMillis()
                        + refreshPeriodNanos() / 1_000_000;
                reportMotion(nextFrame);
            }
            return bounds;
        }

        private void reportMotion(long startMillis) {
            reportKeyboardMotion(from, to, startMillis, keyboard.getDurationMillis(),
                    keyboard.getInterpolator());
        }

        // The system sets the start time with the first frame, so it is only known after that.
        @Override
        public WindowInsets onProgress(WindowInsets all, List<WindowInsetsAnimation> running) {
            if (keyboard != null) {
                long time = AnimationUtils.currentAnimationTimeMillis();
                float progress = keyboard.getFraction();
                if (!isStartExact && progress > 0) {
                    isStartExact = true;
                    reportMotion(
                            time - Math.round((double) progress * keyboard.getDurationMillis()));
                }
                app.presentKeyboardFrame(time * 1_000_000);
            } else if (control == null && !animations.isEmpty()
                    && !insetsIn(all).equals(lastSent)) {
                send(insetsIn(all));
            }
            return all;
        }

        @Override
        public void onEnd(WindowInsetsAnimation animation) {
            if (animation == keyboard) {
                keyboard = null;
            }
            if (animations.remove(animation)) {
                asyncHandler.post(InsetsController.this::reportInsetsAtRest);
            }
        }
    }

    private final class SystemSlide implements Choreographer.FrameCallback {
        private final int from;
        private final int to;
        private final long start;
        private final long millis;

        SystemSlide(int from, int to) {
            this.from = from;
            this.to = to;
            start = AnimationUtils.currentAnimationTimeMillis();
            millis = to > from ? SYSTEM_SHOWING_MILLIS : SYSTEM_HIDING_MILLIS;
            reportKeyboardMotion(from, to, start, millis, SYSTEM_CURVE);
            Choreographer.getInstance().postFrameCallback(this);
        }

        int height() {
            float gone = AnimationUtils.currentAnimationTimeMillis() - start;
            float part = SYSTEM_CURVE.getInterpolation(Math.min(1, gone / millis));
            return Math.round(from + (to - from) * part);
        }

        @Override
        public void doFrame(long nanos) {
            app.presentKeyboardFrame(nanos);
            long last = (start + millis) * 1_000_000 + MOST_FRAMES_AHEAD * refreshPeriodNanos();
            if (systemSlide == this && nanos < last) {
                Choreographer.getInstance().postFrameCallback(this);
            } else if (systemSlide == this) {
                systemSlide = null;
                reportInsetsAtRest();
            }
        }
    }

    private final class KeyboardControl implements WindowInsetsAnimationControlListener {
        private final boolean startsVisible;
        private boolean targetVisible;
        private boolean isHeld;
        private boolean isMoving;
        private int inset;
        private WindowInsetsAnimationController controller;

        KeyboardControl(boolean startsVisible, boolean targetVisible) {
            this.startsVisible = startsVisible;
            this.targetVisible = targetVisible;
        }

        void acquire() {
            controller = null;
            window.getInsetsController().controlWindowInsetsAnimation(
                    WindowInsets.Type.ime(), -1, null, null, this);
        }

        @Override
        public void onReady(WindowInsetsAnimationController controller, int types) {
            this.controller = controller;
            inset = isMoving ? inset : insetWhen(startsVisible);
            if (isHeld) {
                stayInPlace();
                reportHeld();
            } else {
                goToTarget();
            }
        }

        private void goToTarget() {
            if (isMoving || inset != insetWhen(targetVisible)) {
                animate();
            } else {
                finish();
            }
        }

        // The system hides a keyboard that is under control and was not placed yet.
        private void stayInPlace() {
            controller.setInsetsAndAlpha(Insets.of(0, 0, 0, inset), 1, 0);
        }

        private void reportHeld() {
            isMoving = true;
            reportKeyboardMotion(inset, HELD, DRIVEN_BY_APP, 0, KEYBOARD_CURVE);
        }

        private int insetWhen(boolean visible) {
            return visible
                    ? controller.getShownStateInsets().bottom
                    : controller.getHiddenStateInsets().bottom;
        }

        private void animate() {
            isMoving = true;
            reportKeyboardMotion(
                    inset, insetWhen(targetVisible), DRIVEN_BY_APP, KEYBOARD_MILLIS, KEYBOARD_CURVE);
        }

        private void finish() {
            int bottom = Math.max(insetWhen(targetVisible), bottomBarInset());
            insets = Insets.of(insets.left, insets.top, insets.right, bottom);
            controller.finish(targetVisible);
        }

        void retarget(boolean visible) {
            if (isHeld || targetVisible != visible) {
                isHeld = false;
                targetVisible = visible;
                updateBackGesture();
                if (controller != null) {
                    animate();
                }
            }
        }

        // The system drops a hidden keyboard after half a second, even one that is coming back.
        void onControllableTypesChanged() {
            if (controller != null && !isHeld && targetVisible && !keyboardVisible) {
                reportHeld();
                acquire();
            }
        }

        void move(int inset, float progress, boolean finished) {
            app.presentKeyboardFrame(0);
            if (controller == null || !controller.isReady()) {
                return;
            }
            this.inset = inset;
            controller.setInsetsAndAlpha(Insets.of(0, 0, 0, inset), 1, progress);
            if (finished && inset == insetWhen(targetVisible)) {
                finish();
            }
        }

        @Override
        public void onFinished(WindowInsetsAnimationController controller) {
            release(controller);
        }

        @Override
        public void onCancelled(WindowInsetsAnimationController ended) {
            boolean cameBeforeItBegan = control == this && controller == null && ended == null;
            if (cameBeforeItBegan) {
                asyncHandler.post(this::leaveItToSystem);
            }
            release(ended);
        }

        private void leaveItToSystem() {
            if (control == null) {
                requestKeyboard(targetVisible);
            }
        }

        private void release(WindowInsetsAnimationController ended) {
            if (control == this && ended == controller) {
                control = null;
                asyncHandler.post(InsetsController.this::reportInsetsAtRest);
            }
        }
    }
}
