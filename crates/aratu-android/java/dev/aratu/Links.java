package dev.aratu;

import java.util.function.Consumer;

/** The links that open the app. Native code takes the first one, and is told of the others. */
final class Links {
    private final Native app;
    private String first;
    private boolean isFirstTaken;
    private String interceptedPrefix;
    private Consumer<String> interceptor;

    Links(Native app) {
        this.app = app;
    }

    void intercept(String scheme, Consumer<String> onLink) {
        interceptedPrefix = scheme + ":";
        interceptor = onLink;
    }

    void stopIntercepting(Consumer<String> onLink) {
        if (interceptor == onLink) {
            interceptor = null;
        }
    }

    void open(String link) {
        if (link == null) {
            return;
        }
        if (interceptor != null && link.startsWith(interceptedPrefix)) {
            interceptor.accept(link);
        } else {
            deliver(link);
        }
    }

    private synchronized void deliver(String link) {
        if (isFirstTaken) {
            app.linkOpened(link);
        } else {
            first = link;
        }
    }

    synchronized String takeFirst() {
        isFirstTaken = true;
        return first;
    }
}
