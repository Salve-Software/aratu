package dev.aratu;

import android.annotation.TargetApi;
import android.app.Activity;
import android.os.Build;
import android.window.BackEvent;
import android.window.OnBackAnimationCallback;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

/**
 * A callback for the back gesture, from Android 13 on. While it is disabled, the system shows its
 * own preview of leaving the app.
 */
@TargetApi(Build.VERSION_CODES.TIRAMISU)
final class BackGesture {
    private final OnBackInvokedDispatcher dispatcher;
    private final OnBackInvokedCallback callback;
    private final int priority;
    private boolean enabled;

    private BackGesture(Activity activity, int priority, OnBackInvokedCallback callback) {
        this.dispatcher = activity.getOnBackInvokedDispatcher();
        this.callback = callback;
        this.priority = priority;
    }

    private static boolean hasProgress() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE;
    }

    static BackGesture forNavigation(Activity activity, Native app) {
        OnBackInvokedCallback callback =
                hasProgress() ? new PreviewCallback(app) : app::backInvoked;
        return new BackGesture(activity, OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
    }

    static BackGesture forKeyboard(Activity activity, Native app, InsetsController insets) {
        OnBackInvokedCallback callback = hasProgress()
                ? new KeyboardCallback(app, insets)
                : () -> insets.setKeyboardVisible(false);
        return new BackGesture(activity, OnBackInvokedDispatcher.PRIORITY_OVERLAY, callback);
    }

    void setEnabled(boolean enable) {
        if (enable && !enabled) {
            dispatcher.registerOnBackInvokedCallback(priority, callback);
        } else if (!enable && enabled) {
            dispatcher.unregisterOnBackInvokedCallback(callback);
        }
        enabled = enable;
    }

    @TargetApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private static final class KeyboardCallback implements OnBackAnimationCallback {
        private final Native app;
        private final InsetsController insets;

        KeyboardCallback(Native app, InsetsController insets) {
            this.app = app;
            this.insets = insets;
        }

        @Override
        public void onBackStarted(BackEvent event) {
            insets.holdKeyboard();
            app.keyboardBackStarted();
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            app.backProgressed(event.getProgress(), event.getTouchY());
        }

        @Override
        public void onBackCancelled() {
            app.keyboardBackEnded();
            insets.releaseKeyboard(true);
        }

        @Override
        public void onBackInvoked() {
            app.keyboardBackEnded();
            insets.setKeyboardVisible(false);
        }
    }

    @TargetApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private static final class PreviewCallback implements OnBackAnimationCallback {
        private final Native app;

        PreviewCallback(Native app) {
            this.app = app;
        }

        @Override
        public void onBackStarted(BackEvent event) {
            app.backStarted(event.getSwipeEdge(), event.getTouchY());
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            app.backProgressed(event.getProgress(), event.getTouchY());
        }

        @Override
        public void onBackCancelled() {
            app.backCancelled();
        }

        @Override
        public void onBackInvoked() {
            app.backInvoked();
        }
    }
}
