package dev.aratu;

import android.os.Build;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import android.widget.TextView;

/**
 * Shows the keyboard of a native view on Android 11, where the window of the view never has the focus.
 * The surface has it instead, in the window of the activity, and does there what the view asks for.
 */
final class KeyboardOfView {
    static final boolean IS_NEEDED = Build.VERSION.SDK_INT < Build.VERSION_CODES.S;

    private final View surface;
    private final View root;
    private boolean isAskedFor;

    KeyboardOfView(View surface, View root) {
        this.surface = surface;
        this.root = root;
        if (IS_NEEDED) {
            InputMethodManager system = root.getContext().getSystemService(InputMethodManager.class);
            root.getViewTreeObserver().addOnGlobalFocusChangeListener(
                    (before, now) -> system.restartInput(surface));
        }
    }

    // The system asks this in each call of a view that is not the field, and does not say in which.
    boolean isFor(View view) {
        boolean isInside = IS_NEEDED && view.getWindowToken() == root.getWindowToken();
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

    InputConnection follow(View focused, InputConnection connection) {
        if (IS_NEEDED && connection == null && isAskedFor) {
            setShown(false);
        }
        boolean endsByItself = IS_NEEDED && connection != null && focused instanceof TextView;
        return endsByItself ? new FieldConnection(connection) : connection;
    }

    private void setShown(boolean isShown) {
        isAskedFor = isShown;
        surface.post(this::update);
    }

    private void update() {
        WindowInsetsController keyboard = surface.getWindowInsetsController();
        if (keyboard != null && isAskedFor) {
            keyboard.show(WindowInsets.Type.ime());
        } else if (keyboard != null) {
            keyboard.hide(WindowInsets.Type.ime());
        }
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
