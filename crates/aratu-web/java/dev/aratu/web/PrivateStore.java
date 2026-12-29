package dev.aratu.web;

import java.util.HashMap;
import java.util.Map;
import java.util.function.BiConsumer;

/**
 * The cookies, the storage and the cache of a private page, on the disk of the app. The system may end the app with
 * something in it, so it is emptied before the page begins too, and not only when the page has ended.
 */
final class PrivateStore {
    private static final String NAME = "aratu-private-";
    private static final Map<Long, PrivateStore> STORES = new HashMap<>();

    private final int number;
    private final BiConsumer<String, Runnable> emptying;
    private int views;
    private boolean isReady;
    private boolean hasPageEnded;

    private PrivateStore(int number, BiConsumer<String, Runnable> emptying) {
        this.number = number;
        this.emptying = emptying;
    }

    static PrivateStore of(long page, BiConsumer<String, Runnable> emptying) {
        return STORES.computeIfAbsent(
                page, unknown -> new PrivateStore(lowestFreeNumber(), emptying));
    }

    static void end(long page) {
        PrivateStore store = STORES.get(page);
        if (store != null) {
            store.hasPageEnded = true;
            store.emptyAtTheEnd();
        }
    }

    String name() {
        return NAME + number;
    }

    void enter(Runnable onReady) {
        views++;
        if (isReady) {
            onReady.run();
            return;
        }
        emptying.accept(name(), () -> {
            isReady = true;
            onReady.run();
        });
    }

    // Only after the view is destroyed, for it would go on writing.
    void leave() {
        views--;
        emptyAtTheEnd();
    }

    private void emptyAtTheEnd() {
        if (hasPageEnded && views == 0) {
            emptying.accept(name(), () -> STORES.values().remove(this));
        }
    }

    private static int lowestFreeNumber() {
        int number = 0;
        while (isTaken(number)) {
            number++;
        }
        return number;
    }

    private static boolean isTaken(int number) {
        return STORES.values().stream().anyMatch(store -> store.number == number);
    }
}
