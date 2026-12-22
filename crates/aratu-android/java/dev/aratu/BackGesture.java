package dev.aratu;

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

    static BackGesture forNavigation(Activity activity) {
        boolean hasProgress = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE;
        OnBackInvokedCallback callback =
                hasProgress ? new PreviewCallback() : Native::backInvoked;
        return new BackGesture(activity, OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
    }

    static BackGesture forKeyboard(Activity activity, OnBackInvokedCallback callback) {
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

    private static final class PreviewCallback implements OnBackAnimationCallback {
        @Override
        public void onBackStarted(BackEvent event) {
            Native.backStarted();
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            Native.backProgressed(event.getProgress());
        }

        @Override
        public void onBackCancelled() {
            Native.backCancelled();
        }

        @Override
        public void onBackInvoked() {
            Native.backInvoked();
        }
    }
}
