package dev.aratu;

/** The native methods, registered before native code calls {@link AratuDelegate#connect}. */
final class Native {
    private Native() {}

    static native void touched(int action, int device, int source, long downTimeMillis, int[] ids,
            long[] times, float[] values);

    static native void wheelTurned(float x, float y, float across, float down, long time);

    static native void keyPressed(
            int code, int character, boolean hasShift, boolean hasAlt, boolean hasControl);

    static native void insetsChanged(int[] insets, int bottomBar);

    static native void keyboardMoving(int[] insets, long[] times, float[] curve);

    static native void presentKeyboardFrame(long vsync);

    static native void textEdited(
            String text, int anchor, int cursor, int composingStart, int composingEnd);

    static native void textSubmitted();

    static native void focusLost();

    static native void menuClosed();

    static native void backStarted(int edge, float y);

    static native void keyboardBackStarted();

    static native void keyboardBackEnded();

    static native void backProgressed(float progress, float y);

    static native void backCancelled();

    static native void backInvoked();

    static native void memoryLow();

    static native void linkOpened(String link);

    static native void accessibilityChanged(boolean enabled);

    static native void accessibilityAction(int id, int action, String text);

    static native void focusRingChanged(int id, int color, int width);

    static native void nativeViewDrawn(long serial);

    static native void touchReturned(
            int action, int finger, long timeMillis, float x, float y);

    static native void runTask(Object argument, long task);
}
