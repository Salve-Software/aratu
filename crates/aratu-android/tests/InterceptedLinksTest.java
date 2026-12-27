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

        links.intercept("app", onFirst);
        links.open("app://first");
        check(first, List.of("app://first"));

        links.intercept("app", onSecond);
        links.stopIntercepting(onFirst);
        links.open("app://second");
        check(first, List.of("app://first"));
        check(second, List.of("app://second"));

        links.stopIntercepting(onSecond);
        links.open("app://later");
        check(second, List.of("app://second"));
        check(links.takeFirst(), "app://later");
    }

    private static void check(Object found, Object expected) {
        if (!expected.equals(found)) {
            throw new AssertionError(found + ", and not " + expected);
        }
    }
}
