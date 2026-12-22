package dev.aratu;

import android.app.Activity;
import android.graphics.Insets;
import android.os.Build;
import android.os.Handler;
import android.view.Display;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsAnimationControlListener;
import android.view.WindowInsetsAnimationController;
import android.view.WindowInsetsController;
import android.view.animation.AnimationUtils;
import android.view.animation.Interpolator;
import android.view.animation.PathInterpolator;

import java.util.ArrayList;
import java.util.List;

/**
 * What covers the edges of the window: the bars of the system, the cutout of the display and the
 * keyboard. Native code is told of them at rest and as they slide, and the app leads the keyboard
 * where the system lets it.
 */
final class Edges {
    private static final int COVERING = WindowInsets.Type.systemBars()
            | WindowInsets.Type.displayCutout()
            | WindowInsets.Type.ime();
    /** How long a keyboard the app leads takes, in milliseconds, and how: as one of the system. */
    private static final long GOES = 285;
    private static final Interpolator GOING = new PathInterpolator(0.2f, 0, 0, 1);
    /** How long all stands still at most until there is a keyboard again, on a way to nowhere. */
    private static final long PATIENCE = 3000;
    private static final int NOWHERE = -1;

    private final Activity activity;
    private final Window window;
    /** What is posted here does not wait for the views to be laid out. */
    private final Handler ahead;
    private final List<WindowInsetsAnimation> moving = new ArrayList<>();
    private Insets now = Insets.NONE;
    private Hand hand;
    private BackGesture back;
    private boolean hasKeyboard;
    private boolean connected;

    Edges(Activity activity, Handler ahead) {
        this.activity = activity;
        this.ahead = ahead;
        window = activity.getWindow();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            back = BackGesture.aheadOfKeyboard(activity, () -> lead(false));
        }
        window.getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            hear(insets);
            return view.onApplyWindowInsets(insets);
        });
        window.getDecorView().setWindowInsetsAnimationCallback(new Following());
        window.getInsetsController().addOnControllableInsetsChangedListener((bars, types) -> {
            if (hand != null) {
                hand.hearControls();
            }
        });
    }

    private void hear(WindowInsets insets) {
        now = insets.getInsets(COVERING);
        hasKeyboard = insets.isVisible(WindowInsets.Type.ime());
        if (back != null) {
            back.hear(hasKeyboard);
        }
        tellAtRest();
    }

    /** From here on native code can be told. */
    void connect() {
        connected = true;
        tellAtRest();
    }

    boolean hasKeyboard() {
        return hasKeyboard;
    }

    /**
     * Not while something moves or the app has the keyboard: what is heard then is where they end,
     * and an animation that takes over only begins as the one before ends.
     */
    private void tellAtRest() {
        if (connected && hand == null && moving.isEmpty()) {
            Native.edgesChanged(now.left, now.top, now.right, now.bottom);
        }
    }

    /** What the bar under the keyboard covers. */
    private int barsBelow() {
        WindowInsets all = window.getDecorView().getRootWindowInsets();
        int others = COVERING & ~WindowInsets.Type.ime();
        return all == null ? 0 : all.getInsets(others).bottom;
    }

    /** Nanoseconds from one refresh of the display to the next. */
    private long period() {
        Display display = activity.getDisplay();
        return (long) (1e9 / (display == null ? 60 : display.getRefreshRate()));
    }

    /** Tells the way of the keyboard: from when, in milliseconds, or as the app leads it if 0. */
    private void tellWay(int from, int to, long began, long lasts, Interpolator interpolator) {
        float[] curve = new float[129];
        for (int step = 0; step < curve.length; step++) {
            float part = (float) step / (curve.length - 1);
            curve[step] = interpolator == null ? part : interpolator.getInterpolation(part);
        }
        long[] times = {began * 1_000_000, lasts * 1_000_000, period()};
        Native.edgesSlide(new int[] {from, to, barsBelow()}, times, curve);
    }

    /** Has the keyboard come or go, led by the app if the system lets it. */
    void lead(boolean shows) {
        WindowInsets all = window.getDecorView().getRootWindowInsets();
        if (hand != null) {
            hand.turn(shows);
        } else if (window.getInsetsController() == null || all == null
                || all.isVisible(WindowInsets.Type.ime()) == shows) {
            ask(shows);
        } else {
            hand = new Hand(shows);
            hand.take();
        }
    }

    private void ask(boolean shows) {
        WindowInsetsController bars = window.getInsetsController();
        if (bars != null && shows) {
            bars.show(WindowInsets.Type.ime());
        } else if (bars != null) {
            bars.hide(WindowInsets.Type.ime());
        }
    }

    /** Puts the keyboard where a frame that is ready makes room for it, and shows the frame. */
    void moveKeyboard(int covered, float done, boolean over) {
        if (hand != null) {
            hand.move(covered, done, over);
        } else {
            Native.showFrame(0);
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
                boolean comes = now.bottom > barsBelow();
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
                long time = AnimationUtils.currentAnimationTimeMillis();
                float gone = keyboard.getFraction();
                if (!timed && gone > 0) {
                    timed = true;
                    tell(time - Math.round((double) gone * keyboard.getDurationMillis()));
                }
                Native.showFrame(time * 1_000_000);
            } else if (connected && hand == null && !moving.isEmpty()) {
                Insets on = insets.getInsets(COVERING);
                Native.edgesChanged(on.left, on.top, on.right, on.bottom);
            }
            return insets;
        }

        @Override
        public void onEnd(WindowInsetsAnimation animation) {
            if (animation == keyboard) {
                keyboard = null;
            }
            if (moving.remove(animation)) {
                ahead.post(Edges.this::tellAtRest);
            }
        }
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
            window.getInsetsController().controlWindowInsetsAnimation(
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
            now = Insets.of(now.left, now.top, now.right, below);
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
            Native.showFrame(0);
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
                ahead.post(Edges.this::tellAtRest);
            }
            return held;
        }
    }
}
