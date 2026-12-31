package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.webkit.WebView;

import java.io.IOException;
import java.util.List;
import java.util.function.BooleanSupplier;

/** Opens a page of the `browser` example apart: it is private and stays within its site. */
public final class PageApartTest extends BrowserTest {
    // The web view has written what a page keeps by then, and not yet which stores there are.
    private static final long KEPT_AFTER_MILLIS = 7_000;
    // Android 11 came with 83 and Android 12 with 91. Phones get newer ones from the store.
    private static final int LAST_TO_TAKE_HEADERS_ALONG = 83;
    private static final int FIRST_WITH_PRIVATE_PAGES = 133;
    private static final String STOPPED = "Stopped before ";
    private static final String REFUSED = "The server answered with error 404";

    private PageServer server;

    @Override
    protected void runTests() {
        try (PageServer opened = new PageServer()) {
            server = opened;
            openApp();
            testWords();
            testPlaceInText();
            testNextPage();
            testPlaceInPage();
            testRequests();
            testLeftApp();
            if (webViewVersion() < FIRST_WITH_PRIVATE_PAGES) {
                testTooOldForPrivacy();
                return;
            }
            testPrivatePage();
            testRules();
            testEndedApp();
        } catch (IOException unexpected) {
            throw new AssertionError(unexpected);
        }
    }

    private void testWords() {
        waitForText("Scroll to the end");
        tapText("Load again");
        SystemClock.sleep(SETTLING_MILLIS);
        waitUntil("a text is loaded again", () -> findText("The mangrove") != null && findText("Load again") != null);
        waitForText("Scroll to the end");
        tapText("Scroll to the end");
        waitUntil("the way to the end goes at the end", () -> findText("Scroll to the end") == null);
        tapText("Scroll to the top");
        waitUntil("the page is back at its top", () -> findText("Scroll to the top") == null);
        check("its end was seen", findText("Scroll to the end") == null);
        List<AccessibilityNodeInfo> fields = findAll(AccessibilityNodeInfo::isEditable);
        write(fields.get(fields.size() - 1), "Heron");
        tapInPageUntil(() -> findText("Heron signed the visitors' book"), () -> findNamed("Sign"));
        tapInPageUntil(() -> findText(STOPPED + "mangrove:the-sea"), () -> findNamed("Out to the sea"));
    }

    private void testPlaceInText() {
        tapText("Scroll to the top");
        waitUntil("the page is back at its top", () -> findText("Scroll to the top") == null);
        visit("https://mangrove.example/#roots");
        waitForText("Scroll to the top");
        tapText("More");
        waitForText("Done");
        boolean isOfTheApp = !waitFor("a way to open it apart", () -> findNamed("Open apart")).isEnabled();
        check("a text has places, and stays one", isOfTheApp && findText("The mangrove") != null);
        tapText("Done");
        waitUntil("the sheet closes", () -> findText("Done") == null);
    }

    private void testNextPage() {
        waitForText("Scroll to the top");
        visit(server.harbor() + "/pier");
        waitForText("The pier is long");
        waitForText("Scroll to the end");
        check("a page is not read as far as the one before it", true);
    }

    private void testPlaceInPage() {
        visit(server.harbor() + "/quay");
        waitForText("The quay is longer");
        waitForText("Scroll to the end");
        visit(server.harbor() + "/quay#buoy");
        waitForText("Scroll to the top");
        check("a place in the page is no other page", findText("Scroll to the end") != null);
    }

    private void testRequests() {
        visit(server.harbor() + "/check card=7");
        waitForText("This is /check");
        check("a form is sent", isAsked("POST /check", "\r\n\r\ncard=7"));
        visit(server.harbor() + "/fog");
        waitForText(REFUSED);
        check("a header is sent", isAsked("GET /fog", "dnt: 1"));
        visit(server.harbor() + "/leave");
        waitForText("This is /there");
        boolean goesAlong = webViewVersion() <= LAST_TO_TAKE_HEADERS_ALONG;
        check("a header is for the site that is asked", isAsked("GET /leave", "dnt: 1")
                && (goesAlong || !isAsked("GET /there", "dnt: 1")));
        visit(server.harbor());
        waitForText("Known as nobody");
        waitUntil("the error is gone", () -> findText(REFUSED) == null);
        testWayBackToRefusedPage();
        visit(server.harbor());
        waitForText("Known as visitor 1");
        waitForText("Found a boat");
        waitUntil("all of a short page is seen", () -> findText("Scroll to the end") == null);
    }

    private static int webViewVersion() {
        String version = WebView.getCurrentWebViewPackage().versionName;
        return Integer.parseInt(version.substring(0, version.indexOf('.')));
    }

    private void testLeftApp() {
        visit(server.elsewhere());
        waitForText("Known as nobody");
        visit(server.elsewhere());
        waitForText(lastVisitor());
        check("a page knows its visitor", true);
        press(KeyEvent.KEYCODE_HOME);
        endProcess();
        openApp();
        visit(server.elsewhere());
        waitForText(lastVisitor());
        check("a page still knows its visitor after the app was left and ended", true);
        visit(server.harbor());
        waitForText("Known as visitor 1");
    }

    private void testWayBackToRefusedPage() {
        visit(server.harbor() + "/fog");
        waitForText(REFUSED);
        visit(server.harbor() + "/check");
        waitUntil("the next page is fine", () -> findText(REFUSED) == null);
        tapText("Back");
        waitForText(REFUSED);
        check("a refused page says so again", true);
    }

    private void testTooOldForPrivacy() {
        openApart();
        waitForText("the web view of this phone is too old for this page");
        check("a page apart is not shown where it would not be private", true);
        openSheet("Back to the usual page");
        visit(server.harbor());
        waitForText("Known as visitor 1");
        check("and the app goes on after it", true);
    }

    private void testPrivatePage() {
        openApart();
        waitForText("Known as nobody");
        waitForText("Found nothing");
        check("a page apart knows nothing of the usual one", true);
        visit(server.harbor());
        waitForText(lastVisitor());
        openSheet("Back to the usual page");
        visit(server.harbor());
        waitForText("Known as visitor 1");
        openApart();
        waitForText("Known as nobody");
        waitForText("Found nothing");
        check("and nothing of the one before it", true);
    }

    private void testRules() {
        check("a frame may be from elsewhere", isAsked("GET /frame", "host: localhost"));
        for (String way : new String[] {"a redirect", "a window", "a form", "a form sent on"}) {
            server.asked.clear();
            int before = server.visits;
            visit(server.harbor());
            waitUntil("it is there again", () -> server.visits > before
                    && findText("Visit " + server.visits) != null && findStopped() == null);
            tapInPageUntil(this::findStopped, () -> findNamed("Leave by " + way));
            waitForText("Leave by " + way);
            boolean mayBeAsked = way.equals("a form sent on");
            check(way + " does not lead out", mayBeAsked || !isAsked("/there", "host: localhost"));
        }
    }

    private void testEndedApp() {
        visit(server.harbor());
        waitForText("Found a boat");
        SystemClock.sleep(KEPT_AFTER_MILLIS);
        shell("am force-stop " + app);
        openApp();
        visit(server.harbor());
        waitForText("Known as visitor 1");
        openApart();
        waitForText("Found nothing");
        check("what an app left as it was ended is gone", true);
    }

    private AccessibilityNodeInfo findStopped() {
        return findText(STOPPED + server.elsewhere() + "/there");
    }

    private void openApart() {
        openSheet("Open apart");
        waitForText("Apart");
    }

    private void openSheet(String choice) {
        tapText("More");
        waitForText("Done");
        tapText(choice);
        waitUntil("the sheet closes", () -> findText("Done") == null);
    }

    private void visit(String address) {
        AccessibilityNodeInfo field = waitFor("the address", () -> findFirst(AccessibilityNodeInfo::isEditable));
        field.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the keyboard", () -> findFirst(node -> node.isEditable() && node.isFocused()));
        write(field, address);
        waitFor("the address", () -> findFirst(node -> node.isFocused() && textOf(node).equals(address)))
                .performAction(AccessibilityAction.ACTION_IME_ENTER.getId());
    }

    private void tapText(String text) {
        check("taps " + text, waitFor(text, () -> findNamed(text))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK));
    }

    private void waitForText(String text) {
        waitFor(text, () -> findNamed(text));
    }

    private AccessibilityNodeInfo findNamed(String text) {
        return findFirst(node -> isNamed(node.getText(), text)
                || isNamed(node.getContentDescription(), text));
    }

    private static boolean isNamed(CharSequence name, String text) {
        return name != null && text.contentEquals(name);
    }

    private String lastVisitor() {
        return "Known as visitor " + server.visitors;
    }

    private boolean isAsked(String request, String part) {
        return server.asked.stream().anyMatch(
                asked -> asked.contains(request) && asked.toLowerCase().contains(part));
    }

    private void waitUntil(String what, BooleanSupplier isSo) {
        waitFor(what, () -> isSo.getAsBoolean() ? findFirst(node -> true) : null);
        check(what, true);
    }
}
