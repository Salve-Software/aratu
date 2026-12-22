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
 * What a native view hangs from, which passes on what the system only tells of the window: what
 * covers its edges, and as that moves. For as long as it has the keys in the place of the native view
 * it is the field that has them there, or else the system would take the keyboard away.
 */
final class NativeViewSurface extends SurfaceView {
    private final NativeViewHost host;
    private WindowInsets edges;

    NativeViewSurface(Activity activity, NativeViewHost host) {
        super(activity);
        this.host = host;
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
        View field = host.root.findFocus();
        return field != null && field.onCheckIsTextEditor();
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        View field = host.root.findFocus();
        return field == null ? null : field.onCreateInputConnection(info);
    }

    /** Tells the native view what covers it, which may be since it was taken elsewhere. */
    void tellEdges() {
        if (edges != null) {
            host.root.hear(host.covered(edges));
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
        host.root.dispatchWindowInsetsAnimationPrepare(goes);
    }

    @Override
    public WindowInsetsAnimation.Bounds dispatchWindowInsetsAnimationStart(
            WindowInsetsAnimation goes, WindowInsetsAnimation.Bounds bounds) {
        host.root.dispatchWindowInsetsAnimationStart(goes, bounds);
        return bounds;
    }

    @Override
    public WindowInsets dispatchWindowInsetsAnimationProgress(
            WindowInsets window, List<WindowInsetsAnimation> running) {
        host.root.dispatchWindowInsetsAnimationProgress(host.covered(window), running);
        return window;
    }

    @Override
    public void dispatchWindowInsetsAnimationEnd(WindowInsetsAnimation goes) {
        host.root.dispatchWindowInsetsAnimationEnd(goes);
    }
}
