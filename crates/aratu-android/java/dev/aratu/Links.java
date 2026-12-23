package dev.aratu;

/** The links that open the app. Native code takes the first one, and is told of the others. */
final class Links {
    private String first;
    private boolean isFirstTaken;

    synchronized void open(String link) {
        if (link == null) {
            return;
        }
        if (isFirstTaken) {
            Native.linkOpened(link);
        } else {
            first = link;
        }
    }

    synchronized String takeFirst() {
        isFirstTaken = true;
        return first;
    }
}
