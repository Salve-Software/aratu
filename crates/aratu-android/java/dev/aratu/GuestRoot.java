package dev.aratu;

import android.app.Activity;
import android.view.ActionMode;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;

import java.util.ArrayDeque;

/**
 * What a guest is in, which gives it the keys as it is touched. What a tap does may bring
 * the keyboard, which only comes to who has them, so the end of one waits for that.
 */
final class GuestRoot extends FrameLayout {
    /** How long a touch waits at most for the guest to have the keys. */
    static final long KEYS = 400;
    /** How long after a touch on the window the system may take the keys from a guest. */
    static final long LOSS = 100;

    private final Activity activity;
    private final Guest guest;
    private final ArrayDeque<MotionEvent> held = new ArrayDeque<>();
    private final Runnable goOn = this::goOn;
    private boolean waits;
    private WindowInsets covered;

    GuestRoot(Activity activity, Guest guest, View view) {
        super(activity);
        this.activity = activity;
        this.guest = guest;
        addView(view);
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        if (!guest.stand.isFocused()) {
            guest.stand.requestFocus();
        }
        if (event.getActionMasked() == MotionEvent.ACTION_UP && !hasWindowFocus()) {
            waitFor(KEYS);
        }
        if (waits) {
            held.add(MotionEvent.obtain(event));
            return true;
        }
        return super.dispatchTouchEvent(event);
    }

    void hear(WindowInsets edges) {
        if (!edges.equals(covered)) {
            covered = edges;
            super.dispatchApplyWindowInsets(edges);
        }
    }

    /** The system knows of nothing that covers it. */
    @Override
    public WindowInsets dispatchApplyWindowInsets(WindowInsets none) {
        return super.dispatchApplyWindowInsets(covered == null ? none : covered);
    }

    /** Keeps what fingers do from the guest until it is given the keys, or for so long. */
    void waitFor(long most) {
        waits = true;
        removeCallbacks(goOn);
        postDelayed(goOn, most);
    }

    private void goOn() {
        waits = false;
        while (!held.isEmpty()) {
            MotionEvent next = held.poll();
            super.dispatchTouchEvent(next);
            next.recycle();
        }
    }

    @Override
    public void dispatchWindowFocusChanged(boolean has) {
        super.dispatchWindowFocusChanged(has);
        if (has) {
            post(goOn);
        } else if (waits) {
            waitFor(KEYS);
        }
    }

    @Override
    public ActionMode startActionModeForChild(
            View child, ActionMode.Callback callback, int type) {
        View window = activity.getWindow().getDecorView();
        return window.startActionMode(new GuestMenu(guest, child, callback), type);
    }
}
