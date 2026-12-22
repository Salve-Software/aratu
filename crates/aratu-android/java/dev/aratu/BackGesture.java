package dev.aratu;

import android.app.Activity;
import android.os.Build;
import android.window.BackEvent;
import android.window.OnBackAnimationCallback;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

/**
 * Hears the back gesture only while it leads somewhere, so that otherwise the system shows where
 * it leaves to. For systems from 33: the ones before have none of what this is made of.
 */
final class BackGesture {
    private final OnBackInvokedDispatcher gestures;
    private final OnBackInvokedCallback heard;
    private final int priority;
    private boolean hears;

    private BackGesture(Activity activity, int priority, OnBackInvokedCallback heard) {
        this.gestures = activity.getOnBackInvokedDispatcher();
        this.heard = heard;
        this.priority = priority;
    }

    /** One that goes back inside the app. */
    static BackGesture inside(Activity activity) {
        boolean tellsProgress = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE;
        OnBackInvokedCallback heard = tellsProgress ? new Previewed() : Native::wentBack;
        return new BackGesture(activity, OnBackInvokedDispatcher.PRIORITY_DEFAULT, heard);
    }

    /** One that is heard ahead of the input method, for the app to lead the keyboard away. */
    static BackGesture aheadOfKeyboard(Activity activity, OnBackInvokedCallback heard) {
        return new BackGesture(activity, OnBackInvokedDispatcher.PRIORITY_OVERLAY, heard);
    }

    void hear(boolean on) {
        if (on && !hears) {
            gestures.registerOnBackInvokedCallback(priority, heard);
        } else if (!on && hears) {
            gestures.unregisterOnBackInvokedCallback(heard);
        }
        hears = on;
    }

    /** Tells how far the gesture went before it goes back, for the app to show where it leads. */
    private static final class Previewed implements OnBackAnimationCallback {
        @Override
        public void onBackStarted(BackEvent event) {
            Native.backStarted();
        }

        @Override
        public void onBackProgressed(BackEvent event) {
            Native.backMoved(event.getProgress());
        }

        @Override
        public void onBackCancelled() {
            Native.backCancelled();
        }

        @Override
        public void onBackInvoked() {
            Native.wentBack();
        }
    }
}
