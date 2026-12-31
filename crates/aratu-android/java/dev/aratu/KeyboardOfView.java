package dev.aratu;

import android.os.Build;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import android.widget.TextView;

/**
 * Shows the keyboard of a native view before Android 13, where only the window of the activity can.
 * It is around the surface of the view, has the focus for it, and does what the view asks for.
 */
final class KeyboardOfView extends FrameLayout {
    static final boolean IS_NEEDED = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU;

    private final NativeViewHost host;
    private boolean isAskedFor;

    KeyboardOfView(NativeViewHost host) {
        super(host.surfaceView.getContext());
        this.host = host;
        addView(host.surfaceView);
        setFocusableInTouchMode(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        InputMethodManager system = getContext().getSystemService(InputMethodManager.class);
        host.root.getViewTreeObserver().addOnGlobalFocusChangeListener(
                (before, now) -> system.restartInput(this));
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return host.isInField();
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        InputConnection connection = host.connectField(info);
        if (connection == null && isAskedFor) {
            setShown(false);
        }
        boolean endsByItself = connection != null && host.root.findFocus() instanceof TextView;
        return endsByItself ? new FieldConnection(connection) : connection;
    }

    // The system asks this in each call of a view that is not the field, and does not say in which.
    @Override
    public boolean checkInputConnectionProxy(View view) {
        boolean isInside = view.getWindowToken() == host.root.getWindowToken();
        if (isInside && isAskedToShow()) {
            setShown(true);
        }
        return isInside;
    }

    private static boolean isAskedToShow() {
        for (StackTraceElement call : new Throwable().getStackTrace()) {
            boolean isBySystem = call.getClassName().equals(InputMethodManager.class.getName());
            if (isBySystem && call.getMethodName().equals("showSoftInput")) {
                return true;
            }
        }
        return false;
    }

    private void setShown(boolean isShown) {
        isAskedFor = isShown;
        post(this::update);
    }

    private void update() {
        WindowInsetsController keyboard = getWindowInsetsController();
        if (keyboard != null && isAskedFor) {
            keyboard.show(WindowInsets.Type.ime());
        } else if (keyboard != null) {
            keyboard.hide(WindowInsets.Type.ime());
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        return host.root.dispatchKeyEvent(event) || super.dispatchKeyEvent(event);
    }

    private final class FieldConnection extends InputConnectionWrapper {
        FieldConnection(InputConnection connection) {
            super(connection, false);
        }

        @Override
        public boolean performEditorAction(int action) {
            boolean isTaken = super.performEditorAction(action);
            if (action == EditorInfo.IME_ACTION_DONE) {
                setShown(false);
            }
            return isTaken;
        }
    }
}
