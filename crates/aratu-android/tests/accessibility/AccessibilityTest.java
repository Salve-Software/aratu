package dev.aratu.accessibility;

import android.accessibilityservice.AccessibilityService;
import android.app.Activity;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.content.Intent;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeoutException;
import java.util.function.Predicate;
import java.util.function.Supplier;

/** Drives the `mail` example with accessibility nodes and events only, like a screen reader. */
public final class AccessibilityTest extends Instrumentation {
    private static final String APP = "dev.aratu.mail";
    private static final long TIMEOUT_MILLIS = 8_000;
    private static final int WORD = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
    private static final int CHARACTER = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER;

    private final List<AccessibilityEvent> events = new ArrayList<>();
    private final StringBuilder log = new StringBuilder();
    private UiAutomation ui;

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override
    public void onStart() {
        ui = getUiAutomation();
        ui.setOnAccessibilityEventListener(event -> {
            if (APP.contentEquals(String.valueOf(event.getPackageName()))) {
                synchronized (events) {
                    events.add(new AccessibilityEvent(event));
                }
            }
        });
        Bundle result = new Bundle();
        try {
            getContext().startActivity(new Intent()
                    .setClassName(APP, "dev.aratu.AratuActivity")
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            testListNodes();
            testCollectionInfo();
            testScrolling();
            testNavigationAndActions();
            testTextField();
            check("a blinking caret sends no events", becomesIdle(1_500));
            testBack();
            result.putString("stream", log + "ok\n");
            finish(Activity.RESULT_OK, result);
        } catch (AssertionError | RuntimeException failure) {
            result.putString("stream", log + "FAILED: " + failure + "\n" + describeScreen());
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private void testListNodes() {
        waitFor("the title", () -> findText("Inbox"));
        List<AccessibilityNodeInfo> readable = findAll(node -> node.getText() != null);
        checkEquals("the first node", "Inbox", textOf(readable.get(0)));
        check("the title is a heading", readable.get(0).isHeading());
        check("the rows are buttons in order", rows().size() > 5 && areInOrder(rows()));

        AccessibilityNodeInfo row = rows().get(1);
        check("a row takes the focus", perform(row, AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS));
        waitForEvent("the focus", AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
        AccessibilityNodeInfo focused = ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY);
        check("the focused node is found", focused != null && focused.equals(row));
    }

    private void testCollectionInfo() {
        AccessibilityNodeInfo.CollectionInfo list = list().getCollectionInfo();
        check("the list has its row count", list != null && list.getRowCount() == 1000);
        AccessibilityNodeInfo.CollectionItemInfo first = rows().get(0).getCollectionItemInfo();
        check("the first row has its index", first != null && first.getRowIndex() == 0);
    }

    private void testScrolling() {
        String firstRow = textOf(rows().get(0));
        check("the list cannot scroll back from the start",
                !offers(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD));
        check("the list scrolls", perform(list(), AccessibilityAction.ACTION_SCROLL_FORWARD));
        AccessibilityEvent scrolled = waitForEvent("the scroll",
                AccessibilityEvent.TYPE_VIEW_SCROLLED, event -> event.getScrollY() > 0);
        check("the event has the scroll range",
                scrolled.getMaxScrollY() > 100 * scrolled.getScrollY());
        check("the next rows are shown",
                !textOf(rows().get(0)).equals(firstRow) && areInOrder(rows()));
        check("the row that left lost the focus",
                ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY) == null);

        List<AccessibilityNodeInfo> rows = rows();
        AccessibilityNodeInfo last = rows.get(rows.size() - 1);
        int rowHeight = boundsOf(rows.get(2)).height();
        if (boundsOf(last).height() < rowHeight) {
            String text = textOf(last);
            perform(last, AccessibilityAction.ACTION_SHOW_ON_SCREEN);
            waitFor("the last row to be fully visible", () -> {
                AccessibilityNodeInfo row = findText(text);
                return row != null && boundsOf(row).height() == rowHeight ? row : null;
            });
        }
        while (offers(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD)) {
            clearEvents();
            perform(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD);
            waitForEvent("the scroll back", AccessibilityEvent.TYPE_VIEW_SCROLLED);
            becomesIdle(300);
        }
        checkEquals("the first row again", firstRow, textOf(rows().get(0)));
    }

    private void testNavigationAndActions() {
        AccessibilityNodeInfo row = rows().get(0);
        perform(row, AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        perform(row, AccessibilityAction.ACTION_CLICK);
        waitFor("the focus at the start of the message", () -> {
            AccessibilityNodeInfo focused = ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY);
            return focused != null && "Back".contentEquals(focused.getText()) ? focused : null;
        });
        AccessibilityNodeInfo body =
                findFirst(node -> textOf(node).contains("the engine stays out of the water"));
        check("the message is a text, not a field", body != null && !body.isEditable()
                && "android.widget.TextView".contentEquals(body.getClassName()));
        AccessibilityNodeInfo flag = waitFor("the flag", () -> findText("Flag"));
        check("the flag is a switch that is off", flag.isCheckable() && !flag.isChecked()
                && "android.widget.Switch".contentEquals(flag.getClassName()));
        perform(flag, AccessibilityAction.ACTION_CLICK);
        waitFor("the flag to be on", () -> {
            AccessibilityNodeInfo current = findText("Flag");
            return current != null && current.isChecked() ? current : null;
        });
        perform(waitFor("the message", () -> findText("Reply")), AccessibilityAction.ACTION_CLICK);
        perform(waitFor("the text field", this::field), AccessibilityAction.ACTION_CLICK);
        AccessibilityNodeInfo send = findText("Send");
        check("an empty reply cannot be sent", send != null && !send.isEnabled()
                && !offers(send, AccessibilityAction.ACTION_CLICK));
        waitFor("the field to be focused", () -> field().isFocused() ? field() : null);
        AccessibilityNodeInfo focused = ui.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
        check("the focused field is found", focused != null && focused.isEditable());
    }

    private void testTextField() {
        check("the label is the hint", field().isShowingHintText());
        clearEvents();
        Bundle text = new Bundle();
        text.putCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "Chego \u00e0s seis");
        check("the text is set", field().performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text));
        AccessibilityEvent changed =
                waitForEvent("the text", AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
        checkEquals("characters added and removed", "13 and 0",
                changed.getAddedCount() + " and " + changed.getRemovedCount());
        waitForFieldText("Chego \u00e0s seis");
        waitFor("the reply to be ready", () -> {
            AccessibilityNodeInfo send = findText("Send");
            return send != null && send.isEnabled() ? send : null;
        });

        select(0, 0);
        checkTraversal(true, WORD, false, 0, 5);
        checkTraversal(true, WORD, false, 6, 8);
        checkTraversal(false, CHARACTER, false, 7, 8);
        checkTraversal(true, WORD, true, 7, 8);
        checkTraversal(true, WORD, true, 9, 13);
        waitFor("the selection", () -> isSelected(7, 13) ? field() : null);
        check("the selection is copied", perform(field(), AccessibilityAction.ACTION_COPY));
        select(13, 13);
        check("the text is pasted", perform(field(), AccessibilityAction.ACTION_PASTE));
        waitForFieldText("Chego \u00e0s seiss seis");
    }

    private void testBack() {
        perform(findText("Cancel"), AccessibilityAction.ACTION_CLICK);
        waitFor("the message again", () -> field() == null ? findText("Reply") : null);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        waitFor("the list again", () -> findText("Reply") == null ? findText("Inbox") : null);
    }

    private void select(int start, int end) {
        Bundle arguments = new Bundle();
        arguments.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, start);
        arguments.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, end);
        field().performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, arguments);
        waitFor("the cursor at " + end, () -> isSelected(start, end) ? field() : null);
    }

    private boolean isSelected(int start, int end) {
        AccessibilityNodeInfo field = field();
        return field.getTextSelectionStart() == start && field.getTextSelectionEnd() == end;
    }

    private void checkTraversal(
            boolean forward, int granularity, boolean extend, int start, int end) {
        clearEvents();
        Bundle arguments = new Bundle();
        arguments.putInt(
                AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT, granularity);
        arguments.putBoolean(
                AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN, extend);
        int action = forward
                ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY;
        check("the cursor moves", field().performAction(action, arguments));
        AccessibilityEvent traversed = waitForEvent("the traversal",
                AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY);
        checkEquals("the traversed range", start + " to " + end,
                traversed.getFromIndex() + " to " + traversed.getToIndex());
    }

    private static String textOf(AccessibilityNodeInfo node) {
        return String.valueOf(node.getText());
    }

    private static Rect boundsOf(AccessibilityNodeInfo node) {
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        return bounds;
    }

    private static boolean areInOrder(List<AccessibilityNodeInfo> nodes) {
        int previousBottom = Integer.MIN_VALUE;
        for (AccessibilityNodeInfo node : nodes) {
            if (boundsOf(node).top < previousBottom) {
                return false;
            }
            previousBottom = boundsOf(node).bottom;
        }
        return true;
    }

    private static boolean offers(AccessibilityNodeInfo node, AccessibilityAction action) {
        return node.getActionList().contains(action);
    }

    private static boolean perform(AccessibilityNodeInfo node, AccessibilityAction action) {
        return node.performAction(action.getId());
    }

    private List<AccessibilityNodeInfo> findAll(Predicate<AccessibilityNodeInfo> predicate) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (root == null && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(50);
            root = ui.getRootInActiveWindow();
        }
        if (root != null && APP.contentEquals(root.getPackageName())) {
            collect(root, predicate, found);
        }
        return found;
    }

    private static void collect(AccessibilityNodeInfo node,
            Predicate<AccessibilityNodeInfo> predicate, List<AccessibilityNodeInfo> found) {
        if (predicate.test(node)) {
            found.add(node);
        }
        for (int index = 0; index < node.getChildCount(); index++) {
            AccessibilityNodeInfo child = node.getChild(index);
            if (child != null) {
                collect(child, predicate, found);
            }
        }
    }

    private AccessibilityNodeInfo findFirst(Predicate<AccessibilityNodeInfo> predicate) {
        List<AccessibilityNodeInfo> found = findAll(predicate);
        return found.isEmpty() ? null : found.get(0);
    }

    private AccessibilityNodeInfo findText(String text) {
        return findFirst(node -> node.getText() != null && textOf(node).equals(text));
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }

    private AccessibilityNodeInfo list() {
        return findFirst(AccessibilityNodeInfo::isScrollable);
    }

    private List<AccessibilityNodeInfo> rows() {
        return findAll(node -> node.isClickable() && node.getParent().isScrollable());
    }

    private void check(String what, boolean condition) {
        if (!condition) {
            throw new AssertionError("expected that " + what);
        }
        log.append("  ").append(what).append('\n');
    }

    private void checkEquals(String what, String expected, String actual) {
        if (!actual.equals(expected)) {
            throw new AssertionError(what + ": expected " + expected + ", found " + actual);
        }
        log.append("  ").append(what).append(": ").append(actual).append('\n');
    }

    private AccessibilityNodeInfo waitFor(String what, Supplier<AccessibilityNodeInfo> find) {
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (SystemClock.uptimeMillis() < deadline) {
            AccessibilityNodeInfo found = find.get();
            if (found != null) {
                return found;
            }
            SystemClock.sleep(50);
        }
        throw new AssertionError("timed out waiting for " + what);
    }

    private void waitForFieldText(String text) {
        waitFor("the text " + text, () -> textOf(field()).equals(text) ? field() : null);
    }

    private AccessibilityEvent waitForEvent(String what, int type) {
        return waitForEvent(what, type, event -> true);
    }

    private AccessibilityEvent waitForEvent(
            String what, int type, Predicate<AccessibilityEvent> predicate) {
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (SystemClock.uptimeMillis() < deadline) {
            synchronized (events) {
                for (AccessibilityEvent event : events) {
                    if (event.getEventType() == type && predicate.test(event)) {
                        return event;
                    }
                }
            }
            SystemClock.sleep(20);
        }
        throw new AssertionError("timed out waiting for the event of " + what);
    }

    private void clearEvents() {
        synchronized (events) {
            events.clear();
        }
    }

    private boolean becomesIdle(long silenceMillis) {
        try {
            ui.waitForIdle(silenceMillis, TIMEOUT_MILLIS);
            return true;
        } catch (TimeoutException neverIdle) {
            return false;
        }
    }

    private String describeScreen() {
        StringBuilder nodes = new StringBuilder("On the screen:\n");
        for (AccessibilityNodeInfo node : findAll(node -> true)) {
            nodes.append("  ").append(node.getClassName()).append(' ').append(node.getText())
                    .append(' ').append(boundsOf(node).toShortString()).append('\n');
        }
        return nodes.toString();
    }
}
