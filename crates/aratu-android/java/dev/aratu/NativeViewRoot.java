package dev.aratu;

import android.app.Activity;
import android.view.ActionMode;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;

import java.util.ArrayDeque;

/**
 * The parent of a native view. It holds the end of a tap until the view has the window focus:
 * the keyboard that the tap may ask for only opens for a focused window.
 */
final class NativeViewRoot extends FrameLayout {
    static final long FOCUS_TIMEOUT_MILLIS = 400;
    static final long FOCUS_LOSS_MILLIS = 100;

    private final Activity activity;
    private final NativeViewHost host;
    private final ArrayDeque<MotionEvent> heldEvents = new ArrayDeque<>();
    private final Runnable releaseTouches = this::releaseTouches;
    private boolean holdsTouches;
    private WindowInsets insets;

    NativeViewRoot(Activity activity, NativeViewHost host, View view) {
        super(activity);
        this.activity = activity;
        this.host = host;
        addView(view);
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        if (!host.surfaceView.isFocused()) {
            host.surfaceView.requestFocus();
        }
        if (event.getActionMasked() == MotionEvent.ACTION_UP && !hasWindowFocus()) {
            holdTouches(FOCUS_TIMEOUT_MILLIS);
        }
        if (holdsTouches) {
            heldEvents.add(MotionEvent.obtain(event));
            return true;
        }
        return super.dispatchTouchEvent(event);
    }

    void holdTouches(long timeoutMillis) {
        holdsTouches = true;
        removeCallbacks(releaseTouches);
        postDelayed(releaseTouches, timeoutMillis);
    }

    private void releaseTouches() {
        holdsTouches = false;
        while (!heldEvents.isEmpty()) {
            MotionEvent event = heldEvents.poll();
            super.dispatchTouchEvent(event);
            event.recycle();
        }
    }

    @Override
    public void dispatchWindowFocusChanged(boolean hasFocus) {
        super.dispatchWindowFocusChanged(hasFocus);
        if (hasFocus) {
            post(releaseTouches);
        } else if (holdsTouches) {
            holdTouches(FOCUS_TIMEOUT_MILLIS);
        }
    }

    void setInsets(WindowInsets insets) {
        if (!insets.equals(this.insets)) {
            this.insets = insets;
            super.dispatchApplyWindowInsets(insets);
        }
    }

    // The insets that the system dispatches to an embedded hierarchy are always empty.
    @Override
    public WindowInsets dispatchApplyWindowInsets(WindowInsets empty) {
        return super.dispatchApplyWindowInsets(insets == null ? empty : insets);
    }

    @Override
    public ActionMode startActionModeForChild(
            View child, ActionMode.Callback callback, int type) {
        View window = activity.getWindow().getDecorView();
        return window.startActionMode(new NativeViewMenu(host, child, callback), type);
    }
}
