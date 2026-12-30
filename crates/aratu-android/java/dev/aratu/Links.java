package dev.aratu;

import java.util.function.Consumer;

/** The links that open the app. Native code takes the first one, and is told of the others. */
final class Links {
    private final Native app;
    private String first;
    private boolean isFirstTaken;
    private String interceptedPrefix;
    private Consumer<String> interceptor;
    private String awaitedPrefix;
    private String late;

    Links(Native app) {
        this.app = app;
    }

    void intercept(String scheme, KeptAsk ask, Consumer<String> onLink) {
        interceptedPrefix = scheme + ":";
        interceptor = onLink;
        String link = ask != null && ask.isAgain ? late : null;
        late = null;
        awaitedPrefix = ask == null ? null : interceptedPrefix;
        if (link != null) {
            onLink.accept(link);
        }
    }

    void stopIntercepting(Consumer<String> onLink) {
        if (interceptor == onLink) {
            interceptor = null;
            awaitedPrefix = null;
        }
    }

    void open(String link) {
        if (link == null) {
            return;
        }
        if (interceptor != null && link.startsWith(interceptedPrefix)) {
            interceptor.accept(link);
        } else if (awaitedPrefix != null && link.startsWith(awaitedPrefix)) {
            late = link;
        } else {
            deliver(link);
        }
    }

    String awaited() {
        return awaitedPrefix;
    }

    void await(String prefix) {
        awaitedPrefix = prefix;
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
