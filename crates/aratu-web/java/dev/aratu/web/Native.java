package dev.aratu.web;

/** What a page tells its app, by the number of its view. */
final class Native {
    private Native() {}

    static native void stateChanged(long id, String url, String title, int progress,
            boolean canGoBack, boolean canGoForward);

    static native void pageArrived(long id, int httpError);

    static native void pageFinished(long id);

    static native void pageEnded(long id);

    static native void loadFailed(long id, String url, String message, int code);

    static native void pageScrolled(long id, float[] sides);

    // Asks whether a rule of the app keeps the page from an address, on any thread, and tells the app if so.
    static native boolean isCaught(long id, String url);

    static native void said(long id, int listener, String text);

    static native void scriptFinished(long id, long scriptId, String result);
}
