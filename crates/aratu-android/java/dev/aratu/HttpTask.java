package dev.aratu;

/** A request in progress, for {@link HttpClient}. */
interface HttpTask {
    void start();

    void resume();

    void cancel();
}
