package dev.aratu;

import android.app.Activity;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import java.util.List;

/**
 * What a guest hangs from, which passes on what the system only tells of the window: what
 * covers its edges, and as that moves. For as long as it has the keys in the place of the guest
 * it is the field that has them there, or else the system would take the keyboard away.
 */
final class GuestStand extends SurfaceView {
    private final Guest guest;
    private WindowInsets edges;

    GuestStand(Activity activity, Guest guest) {
        super(activity);
        this.guest = guest;
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        requestApplyInsets();
    }

    void handOver() {
        if (requestFocus()) {
            onFocusChanged(true, View.FOCUS_DOWN, null);
        }
    }

    @Override
    public boolean onCheckIsTextEditor() {
        View field = guest.root.findFocus();
        return field != null && field.onCheckIsTextEditor();
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        View field = guest.root.findFocus();
        return field == null ? null : field.onCreateInputConnection(info);
    }

    /** Tells the guest what covers it, which may be since it was taken elsewhere. */
    void tellEdges() {
        if (edges != null) {
            guest.root.hear(guest.covered(edges));
        }
    }

    @Override
    public WindowInsets dispatchApplyWindowInsets(WindowInsets window) {
        edges = window;
        tellEdges();
        return window;
    }

    @Override
    public void dispatchWindowInsetsAnimationPrepare(WindowInsetsAnimation goes) {
        guest.root.dispatchWindowInsetsAnimationPrepare(goes);
    }

    @Override
    public WindowInsetsAnimation.Bounds dispatchWindowInsetsAnimationStart(
            WindowInsetsAnimation goes, WindowInsetsAnimation.Bounds bounds) {
        guest.root.dispatchWindowInsetsAnimationStart(goes, bounds);
        return bounds;
    }

    @Override
    public WindowInsets dispatchWindowInsetsAnimationProgress(
            WindowInsets window, List<WindowInsetsAnimation> running) {
        guest.root.dispatchWindowInsetsAnimationProgress(guest.covered(window), running);
        return window;
    }

    @Override
    public void dispatchWindowInsetsAnimationEnd(WindowInsetsAnimation goes) {
        guest.root.dispatchWindowInsetsAnimationEnd(goes);
    }
}
