package dev.aratu.web;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import java.util.Queue;
import java.util.function.BiConsumer;

/** When the store of a private page is emptied. It needs no phone: `scripts/check_java.sh`. */
final class PrivateStoreTest {
    private static final Queue<Runnable> UNDER_WAY = new ArrayDeque<>();
    private static final List<String> EMPTIED = new ArrayList<>();
    private static final BiConsumer<String, Runnable> EMPTYING = (name, onEmpty) -> {
        EMPTIED.add(name);
        UNDER_WAY.add(onEmpty);
    };

    private PrivateStoreTest() {}

    public static void main(String[] arguments) {
        aPageWaitsUntilItsStoreIsEmpty();
        aPageThatIsShownAgainFindsWhatItKept();
        aStoreIsEmptiedOnceItsPageAndItsViewsAreGone();
        pagesThatAreOpenAtOnceHaveAStoreEach();
        aStoreIsNotGivenAwayBeforeItIsEmpty();
        aPageThatWasNeverShownHasNoStore();
    }

    private static void aPageWaitsUntilItsStoreIsEmpty() {
        List<String> told = new ArrayList<>();
        PrivateStore store = PrivateStore.of(1, EMPTYING);
        store.enter(() -> told.add("loads"));
        expect(told, List.of());
        finishEmptying("aratu-private-0");
        expect(told, List.of("loads"));
        close(1, store);
    }

    private static void aPageThatIsShownAgainFindsWhatItKept() {
        PrivateStore store = PrivateStore.of(1, EMPTYING);
        store.enter(() -> {});
        finishEmptying("aratu-private-0");
        store.leave();
        expect(EMPTIED, List.of());
        List<String> told = new ArrayList<>();
        PrivateStore again = PrivateStore.of(1, EMPTYING);
        again.enter(() -> told.add("loads"));
        expect(told, List.of("loads"));
        close(1, again);
    }

    private static void aStoreIsEmptiedOnceItsPageAndItsViewsAreGone() {
        PrivateStore store = PrivateStore.of(1, EMPTYING);
        store.enter(() -> {});
        finishEmptying("aratu-private-0");
        PrivateStore.end(1);
        expect(EMPTIED, List.of());
        store.leave();
        finishEmptying("aratu-private-0");
    }

    private static void pagesThatAreOpenAtOnceHaveAStoreEach() {
        PrivateStore first = PrivateStore.of(1, EMPTYING);
        PrivateStore second = PrivateStore.of(2, EMPTYING);
        first.enter(() -> {});
        second.enter(() -> {});
        finishEmptying("aratu-private-0", "aratu-private-1");
        close(1, first);
        PrivateStore third = PrivateStore.of(3, EMPTYING);
        third.enter(() -> {});
        finishEmptying("aratu-private-0");
        close(3, third);
        second.leave();
        PrivateStore.end(2);
        finishEmptying("aratu-private-1");
    }

    private static void aStoreIsNotGivenAwayBeforeItIsEmpty() {
        PrivateStore first = PrivateStore.of(1, EMPTYING);
        first.enter(() -> {});
        finishEmptying("aratu-private-0");
        first.leave();
        PrivateStore.end(1);
        PrivateStore second = PrivateStore.of(2, EMPTYING);
        second.enter(() -> {});
        finishEmptying("aratu-private-0", "aratu-private-1");
        second.leave();
        PrivateStore.end(2);
        finishEmptying("aratu-private-1");
    }

    private static void aPageThatWasNeverShownHasNoStore() {
        PrivateStore.end(7);
        expect(EMPTIED, List.of());
    }

    private static void close(long page, PrivateStore store) {
        store.leave();
        PrivateStore.end(page);
        finishEmptying(store.name());
    }

    private static void finishEmptying(String... names) {
        expect(EMPTIED, List.of(names));
        EMPTIED.clear();
        while (!UNDER_WAY.isEmpty()) {
            UNDER_WAY.remove().run();
        }
    }

    private static void expect(List<String> found, List<String> expected) {
        if (!found.equals(expected)) {
            throw new AssertionError("expected " + expected + ", found " + found);
        }
    }
}
