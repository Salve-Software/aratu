package dev.aratu;

import android.app.Activity;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import java.util.List;

/**
 * The surface that shows a native view. It forwards the insets of the window, and acts as the
 * text field of the view: the system hides the keyboard if the focused view is not one.
 */
final class NativeViewSurface extends SurfaceView {
    private final NativeViewHost host;
    private WindowInsets windowInsets;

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

    // The keyboard obeys the window that it is for, which is that of the view.
    WindowInsetsController keyboardController() {
        return host.root.getWindowInsetsController();
    }

    void takeFocus() {
        if (requestFocus()) {
            onFocusChanged(true, View.FOCUS_DOWN, null);
        }
    }

    @Override
    public boolean onCheckIsTextEditor() {
        View focused = host.root.findFocus();
        return focused != null && focused.onCheckIsTextEditor();
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        View focused = host.root.findFocus();
        return focused == null ? null : focused.onCreateInputConnection(info);
    }

    void forwardInsets() {
        if (windowInsets != null) {
            host.root.setInsets(host.insetsFrom(windowInsets));
        }
    }

    @Override
    public WindowInsets dispatchApplyWindowInsets(WindowInsets insets) {
        windowInsets = insets;
        forwardInsets();
        return insets;
    }

    @Override
    public void dispatchWindowInsetsAnimationPrepare(WindowInsetsAnimation animation) {
        host.root.dispatchWindowInsetsAnimationPrepare(animation);
    }

    @Override
    public WindowInsetsAnimation.Bounds dispatchWindowInsetsAnimationStart(
            WindowInsetsAnimation animation, WindowInsetsAnimation.Bounds bounds) {
        host.root.dispatchWindowInsetsAnimationStart(animation, bounds);
        return bounds;
    }

    @Override
    public WindowInsets dispatchWindowInsetsAnimationProgress(
            WindowInsets insets, List<WindowInsetsAnimation> running) {
        host.root.dispatchWindowInsetsAnimationProgress(host.insetsFrom(insets), running);
        return insets;
    }

    @Override
    public void dispatchWindowInsetsAnimationEnd(WindowInsetsAnimation animation) {
        host.root.dispatchWindowInsetsAnimationEnd(animation);
    }
}
