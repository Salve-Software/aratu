package dev.aratu;

import android.os.Build;
import android.view.KeyEvent;
import android.view.View;
import android.window.OnBackInvokedDispatcher;

/**
 * Goes back in the app by the back key while a native view has the focus. The window of the view
 * gets the keys then, and only from Android 15 on the system passes this one on.
 */
final class BackOfView {
    private static final boolean IS_NEEDED =
            Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM;

    private final Runnable goBack;

    BackOfView(Runnable goBack) {
        this.goBack = goBack;
    }

    void listenTo(View root) {
        if (IS_NEEDED && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            root.findOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, goBack::run);
        }
    }

    boolean take(KeyEvent event) {
        boolean isBack = IS_NEEDED && event.getKeyCode() == KeyEvent.KEYCODE_BACK;
        if (isBack && event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
            goBack.run();
        }
        return isBack;
    }
}
