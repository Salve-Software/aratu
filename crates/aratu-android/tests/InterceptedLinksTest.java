package dev.aratu;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/** Pages to sign in that wait for their links. It needs no phone: `scripts/check_java.sh`. */
final class InterceptedLinksTest {
    private InterceptedLinksTest() {}

    public static void main(String[] arguments) {
        Links links = new Links(null);
        List<String> first = new ArrayList<>();
        List<String> second = new ArrayList<>();
        Consumer<String> onFirst = first::add;
        Consumer<String> onSecond = second::add;

        links.intercept("app", null, onFirst);
        links.open("app://first");
        check(first, List.of("app://first"));

        links.intercept("app", null, onSecond);
        links.stopIntercepting(onFirst);
        links.open("app://second");
        check(first, List.of("app://first"));
        check(second, List.of("app://second"));

        links.stopIntercepting(onSecond);
        links.open("app://later");
        check(second, List.of("app://second"));
        check(links.takeFirst(), "app://later");
        check(String.valueOf(links.awaited()), "null");

        keepTheLinkForTheNextProcess();
    }

    private static void keepTheLinkForTheNextProcess() {
        Links links = new Links(null);
        List<String> found = new ArrayList<>();
        Consumer<String> onLink = found::add;
        links.intercept("app", new KeptAsk("sign in 0", false), onLink);
        check(links.awaited(), "app:");

        Links next = new Links(null);
        next.await(links.awaited());
        next.open("app://signed-in");
        check(found, List.of());
        next.intercept("app", new KeptAsk("sign in 0", true), onLink);
        check(found, List.of("app://signed-in"));
        next.stopIntercepting(onLink);
        check(String.valueOf(next.takeFirst()), "null");
        next.intercept("app", new KeptAsk("sign in 0", false), onLink);
        check(found, List.of("app://signed-in"));
    }

    private static void check(Object found, Object expected) {
        if (!expected.equals(found)) {
            throw new AssertionError(found + ", and not " + expected);
        }
    }
}
