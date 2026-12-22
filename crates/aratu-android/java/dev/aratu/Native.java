package dev.aratu;

/** What Java tells native code, which registers these before it calls {@link AratuActivity#connect}. */
final class Native {
    private Native() {}

    static native void edgesSlide(int[] ends, long[] times, float[] curve);

    static native void showFrame(long refresh);

    static native void edgesChanged(int left, int top, int right, int bottom);

    static native void edited(
            String content, int anchor, int cursor, int composingFrom, int composingTo);

    static native void submitted();

    static native void wentBack();

    static native void backStarted();

    static native void backMoved(float progress);

    static native void backCancelled();

    static native void shortOfMemory();

    static native void menuClosed();

    static native void reading(boolean on);

    static native void asked(int number, int action, String text);

    static native void marked(int number, int color, int width);

    static native void opened(String link);

    static native void run(Object activity, long task);

    static native void nativeViewDrawn(long serial);
}
