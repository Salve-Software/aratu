package dev.aratu;

import android.app.Activity;
import android.view.Surface;

/**
 * The app of native code, and what its activity tells it. The library exports {@code open}, which
 * registers the others, and {@code run}, which returns when the app has ended, or at once on the
 * main thread and on one that all the apps of the library share. An app that has the main thread for
 * itself {@code wasReplaced} by that of another activity, with its state saved.
 */
final class Native {
    // Native code knows the app by it.
    private final long number;

    Native(Activity activity, AratuDelegate delegate, byte[] savedState,
            boolean isOnMainThread) {
        number = open(activity, delegate, savedState, isOnMainThread);
    }

    private static native long open(Activity activity, AratuDelegate delegate, byte[] savedState,
            boolean isOnMainThread);

    native void run();

    // Native code calls this in each callback of the looper. It finds the classes of the app only
    // from a method of the app.
    static void turn(long number) {
        takeTurn(number);
    }

    private static native void takeTurn(long number);

    static native boolean shareAThread();

    static native void runTask(Object argument, long task);

    native boolean wasReplaced();

    native void started();

    native void resumed();

    native void paused();

    native void stopped();

    native void destroyed();

    native byte[] saveState();

    native void configurationChanged(int density, boolean isDark, float fontScale);

    native void preferencesChanged(
            int addedWeight, boolean removesAnimations, boolean hasMoreContrast);

    native void memoryLow();

    native void surfaceCreated(Surface surface, Surface parent);

    native void surfaceChanged(Surface surface, Surface parent);

    native void surfaceRedrawNeeded();

    native void surfaceDestroyed();

    native void touched(int action, int device, int source, long downTimeMillis, int[] ids,
            long[] times, float[] values);

    native void wheelTurned(float x, float y, float across, float down, long time);

    native void keyPressed(
            int code, int character, boolean hasShift, boolean hasAlt, boolean hasControl);

    native void insetsChanged(int[] insets, int bottomBar);

    native void keyboardMoving(int[] insets, long[] times, float[] curve);

    native void presentKeyboardFrame(long vsync);

    native void textEdited(int number, String text, int anchor, int cursor, int composingStart,
            int composingEnd);

    native void fieldFilled(int number, String text);

    native void textSubmitted();

    native void focusLost();

    native void menuClosed();

    native void backStarted(int edge, float y);

    native void keyboardBackStarted();

    native void keyboardBackEnded();

    native void backProgressed(float progress, float y);

    native void backCancelled();

    native void backInvoked();

    native void linkOpened(String link);

    native void accessibilityChanged(boolean enabled);

    native void accessibilityAction(int id, int action, String text);

    native void focusRingChanged(int id, int color, int width);

    native void nativeViewDrawn(long serial);

    native void nativeFieldShown(int view, int left, int top, int right, int bottom);

    native void touchReturned(int action, int finger, long timeMillis, float x, float y);
}
