package dev.aratu.tests;

import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.BooleanSupplier;
import java.util.function.Predicate;

/**
 * A password manager of its own fills in the fields of a page of the `components` example, and is to save
 * what was typed there as the page leaves. The one of the phone is not asked.
 */
public final class PasswordsTest extends AppTest {
    private static final String SETTING = "secure autofill_service";
    private static final String HINTS = "username emailAddress;password;";
    private static final String NAME = "bea@example.com";
    private static final String PASSWORD = "high-tide-30";

    public PasswordsTest() {
        super("dev.aratu.components");
    }

    @Override
    protected void runTests() {
        String before = shell("settings get " + SETTING).trim();
        shell("settings put " + SETTING + " dev.aratu.tests/.PasswordKeeper");
        try {
            readAllWindows();
            openApp();
            type();
            fillIn();
        } finally {
            boolean hadNone = before.isEmpty() || before.equals("null");
            shell("settings " + (hadNone ? "delete " + SETTING : "put " + SETTING + " " + before));
        }
    }

    private void type() {
        enter(0);
        write(0, NAME, NAME);
        write(1, PASSWORD, dots(PASSWORD.length()));
        leaveAnd("Save", NAME + ';' + PASSWORD + ';');
    }

    private void fillIn() {
        enter(1);
        click(waitFor("the account that is known", () -> findInAll(PasswordKeeper.ACCOUNT)));
        waitFor("the name", () -> isWritten(0, PasswordKeeper.NAME));
        waitFor("the password", () -> isWritten(1, dots(PasswordKeeper.PASSWORD.length())));
        check("both fields are filled in", true);
        press(KeyEvent.KEYCODE_0);
        waitFor("a letter more", () -> isWritten(1, dots(PasswordKeeper.PASSWORD.length() + 1)));
        check("what is typed goes after it", true);
        leaveAnd("Update", PasswordKeeper.NAME + ';' + PasswordKeeper.PASSWORD + "0;");
    }

    private void enter(int field) {
        waitFor("the page with the fields", this::openFields);
        PasswordKeeper.asked = "";
        click(fields().get(field));
        waitForAll("the service to be asked", () -> !PasswordKeeper.asked.isEmpty());
        checkEquals("it hears what the fields are for", HINTS, PasswordKeeper.asked);
    }

    private void write(int field, String text, String shown) {
        write(fields().get(field), text);
        waitFor("what is typed", () -> isWritten(field, shown));
    }

    private void leaveAnd(String offer, String expected) {
        PasswordKeeper.saved = "";
        check("nothing is offered while the page is there", findInAll(offer) == null);
        click(waitFor("the way back", this::wayBack));
        click(waitFor("the offer to keep it: " + offer, () -> findInAll(offer)));
        waitForAll("what is kept", () -> !PasswordKeeper.saved.isEmpty());
        checkEquals("the service is to keep", expected, PasswordKeeper.saved);
    }

    private void waitForAll(String what, BooleanSupplier isThere) {
        waitFor(what, () -> isThere.getAsBoolean() ? ui.getWindows().get(0).getRoot() : null);
    }

    private AccessibilityNodeInfo openFields() {
        List<AccessibilityNodeInfo> fields = fields();
        if (fields.size() == 2) {
            return fields.get(0);
        }
        AccessibilityNodeInfo row = findText("Text field");
        if (row != null) {
            click(row);
        } else {
            findFirst(AccessibilityNodeInfo::isScrollable)
                    .performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
        }
        SystemClock.sleep(SETTLING_MILLIS);
        return null;
    }

    // What the service shows over the app may be the window in front.
    private List<AccessibilityNodeInfo> fields() {
        return findInWindows(AccessibilityNodeInfo::isEditable);
    }

    private AccessibilityNodeInfo isWritten(int field, String text) {
        List<AccessibilityNodeInfo> fields = fields();
        boolean isThere = fields.size() == 2 && textOf(fields.get(field)).equals(text);
        return isThere ? fields.get(field) : null;
    }

    private static String dots(int count) {
        return String.join("", Collections.nCopies(count, "\u2022"));
    }

    private static void click(AccessibilityNodeInfo node) {
        AccessibilityNodeInfo button = node;
        while (!button.isClickable() && button.getParent() != null) {
            button = button.getParent();
        }
        button.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    // The bar with three buttons, which an older phone has, says "Back" too.
    private AccessibilityNodeInfo wayBack() {
        List<AccessibilityNodeInfo> found = findInWindows(node ->
                app.contentEquals(node.getPackageName()) && textOf(node).equals("Back"));
        return found.isEmpty() ? null : found.get(0);
    }

    private AccessibilityNodeInfo findInAll(String text) {
        List<AccessibilityNodeInfo> found = findInWindows(node -> textOf(node).equalsIgnoreCase(text));
        return found.isEmpty() ? null : found.get(0);
    }

    private List<AccessibilityNodeInfo> findInWindows(Predicate<AccessibilityNodeInfo> predicate) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            AccessibilityNodeInfo root = window.getRoot();
            if (root != null) {
                collect(root, predicate, found);
            }
        }
        return found;
    }
}
