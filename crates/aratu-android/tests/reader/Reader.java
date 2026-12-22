package dev.aratu.reader;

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

/** Uses the `mail` example by its accessibility nodes and events alone, as a screen reader does. */
public final class Reader extends Instrumentation {
    private static final String APP = "dev.aratu.mail";
    private static final long PATIENCE = 8_000;
    private static final int WORD = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
    private static final int CHARACTER = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER;

    private final List<AccessibilityEvent> heard = new ArrayList<>();
    private final StringBuilder said = new StringBuilder();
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
                synchronized (heard) {
                    heard.add(new AccessibilityEvent(event));
                }
            }
        });
        Bundle result = new Bundle();
        try {
            getContext().startActivity(new Intent()
                    .setClassName(APP, "dev.aratu.AratuActivity")
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            readTheList();
            counts();
            turnPages();
            openAndAnswer();
            write();
            check("a blinking caret says nothing", comesToRest(1_500));
            goBack();
            result.putString("stream", said + "ok\n");
            finish(Activity.RESULT_OK, result);
        } catch (AssertionError | RuntimeException failure) {
            result.putString("stream", said + "FAILED: " + failure + "\n" + describe());
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private void readTheList() {
        await("the title", () -> find("Inbox"));
        List<AccessibilityNodeInfo> read = readable();
        same("what is read first is", "Inbox", text(read.get(0)));
        check("the title is a heading", read.get(0).isHeading());
        check("rows are buttons in order", rows().size() > 5 && inOrder(rows()));

        AccessibilityNodeInfo row = rows().get(1);
        check("a row takes the focus", act(row, AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS));
        hear("the focus", AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED, event -> true);
        AccessibilityNodeInfo focused = ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY);
        check("the focus is found", focused != null && focused.equals(row));
    }

    private void turnPages() {
        String first = text(rows().get(0));
        check("nothing is before the start",
                !offers(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD));
        check("a page is turned", act(list(), AccessibilityAction.ACTION_SCROLL_FORWARD));
        AccessibilityEvent scrolled = hear("the scrolling",
                AccessibilityEvent.TYPE_VIEW_SCROLLED, event -> event.getScrollY() > 0);
        check("it is told how far it goes", scrolled.getMaxScrollY() > 100 * scrolled.getScrollY());
        check("other rows are read", !text(rows().get(0)).equals(first) && inOrder(rows()));
        check("the row out of sight lost the focus",
                ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY) == null);

        List<AccessibilityNodeInfo> rows = rows();
        AccessibilityNodeInfo last = rows.get(rows.size() - 1);
        int whole = height(rows.get(2));
        if (height(last) < whole) {
            String half = text(last);
            act(last, AccessibilityAction.ACTION_SHOW_ON_SCREEN);
            await("the last row, whole", () -> {
                AccessibilityNodeInfo shown = find(half);
                return shown != null && height(shown) == whole ? shown : null;
            });
        }
        while (offers(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD)) {
            forget();
            act(list(), AccessibilityAction.ACTION_SCROLL_BACKWARD);
            hear("the scrolling back", AccessibilityEvent.TYPE_VIEW_SCROLLED, event -> true);
            comesToRest(300);
        }
        same("back at the start is", first, text(rows().get(0)));
    }

    private void counts() {
        AccessibilityNodeInfo.CollectionInfo all = list().getCollectionInfo();
        check("the list says how many it has", all != null && all.getRowCount() == 1000);
        AccessibilityNodeInfo.CollectionItemInfo first = rows().get(0).getCollectionItemInfo();
        check("and where its first row is", first != null && first.getRowIndex() == 0);
    }

    private void openAndAnswer() {
        AccessibilityNodeInfo row = rows().get(0);
        act(row, AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        act(row, AccessibilityAction.ACTION_CLICK);
        await("the reader at the start of the message", () -> {
            AccessibilityNodeInfo read = ui.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY);
            return read != null && "Back".contentEquals(read.getText()) ? read : null;
        });
        AccessibilityNodeInfo words =
                first(node -> text(node).contains("the engine stays out of the water"));
        check("what it says is a text, not a field", words != null && !words.isEditable()
                && "android.widget.TextView".contentEquals(words.getClassName()));
        AccessibilityNodeInfo flag = await("the flag", () -> find("Flag"));
        check("the flag is a switch that is off",
                flag.isCheckable() && !flag.isChecked()
                        && "android.widget.Switch".contentEquals(flag.getClassName()));
        act(flag, AccessibilityAction.ACTION_CLICK);
        await("the flag on", () -> {
            AccessibilityNodeInfo now = find("Flag");
            return now != null && now.isChecked() ? now : null;
        });
        act(await("the message", () -> find("Reply")), AccessibilityAction.ACTION_CLICK);
        act(await("a field", this::field), AccessibilityAction.ACTION_CLICK);
        AccessibilityNodeInfo send = find("Send");
        check("sending waits for an answer", send != null && !send.isEnabled()
                && !offers(send, AccessibilityAction.ACTION_CLICK));
        await("the field in use", () -> field().isFocused() ? field() : null);
        AccessibilityNodeInfo writing = ui.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
        check("what is written in is found", writing != null && writing.isEditable());
    }

    private void write() {
        check("its name is its hint", field().isShowingHintText());
        forget();
        Bundle text = new Bundle();
        text.putCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "Chego \u00e0s seis");
        check("a text is taken",
                field().performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text));
        AccessibilityEvent written = hear("the text",
                AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED, event -> true);
        same("what was written adds and takes", "13 and 0",
                written.getAddedCount() + " and " + written.getRemovedCount());
        awaitText("Chego \u00e0s seis");
        await("sending is on", () -> {
            AccessibilityNodeInfo send = find("Send");
            return send != null && send.isEnabled() ? send : null;
        });

        select(0, 0);
        step(true, WORD, false, 0, 5);
        step(true, WORD, false, 6, 8);
        step(false, CHARACTER, false, 7, 8);
        step(true, WORD, true, 7, 8);
        step(true, WORD, true, 9, 13);
        await("a selection", () -> selects(7, 13) ? field() : null);
        check("it is copied", act(field(), AccessibilityAction.ACTION_COPY));
        select(13, 13);
        check("it is pasted", act(field(), AccessibilityAction.ACTION_PASTE));
        awaitText("Chego \u00e0s seiss seis");
    }

    private void goBack() {
        act(find("Cancel"), AccessibilityAction.ACTION_CLICK);
        await("the message again", () -> field() == null ? find("Reply") : null);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
        await("the list again", () -> find("Reply") == null ? find("Inbox") : null);
    }

    private void select(int start, int end) {
        Bundle ends = new Bundle();
        ends.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, start);
        ends.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, end);
        field().performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, ends);
        await("the cursor at " + end, () -> selects(start, end) ? field() : null);
    }

    private boolean selects(int start, int end) {
        AccessibilityNodeInfo field = field();
        return field.getTextSelectionStart() == start && field.getTextSelectionEnd() == end;
    }

    /** Steps through the text of the field, and checks what is said to have been stepped over. */
    private void step(boolean on, int unit, boolean extend, int from, int to) {
        forget();
        Bundle how = new Bundle();
        how.putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT, unit);
        how.putBoolean(AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN, extend);
        int action = on
                ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY;
        check("a step is taken", field().performAction(action, how));
        AccessibilityEvent over = hear("the step",
                AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY, event -> true);
        same("the step goes over", from + " to " + to,
                over.getFromIndex() + " to " + over.getToIndex());
    }

    private static String text(AccessibilityNodeInfo node) {
        return String.valueOf(node.getText());
    }

    private static int height(AccessibilityNodeInfo node) {
        return bounds(node).height();
    }

    private static Rect bounds(AccessibilityNodeInfo node) {
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        return bounds;
    }

    private static boolean inOrder(List<AccessibilityNodeInfo> nodes) {
        int foot = Integer.MIN_VALUE;
        for (AccessibilityNodeInfo node : nodes) {
            if (bounds(node).top < foot) {
                return false;
            }
            foot = bounds(node).bottom;
        }
        return true;
    }

    private static boolean offers(AccessibilityNodeInfo node, AccessibilityAction action) {
        return node.getActionList().contains(action);
    }

    private static boolean act(AccessibilityNodeInfo node, AccessibilityAction action) {
        return node.performAction(action.getId());
    }

    /** What is on screen in reading order, once a window is: every node, or those `wanted`. */
    private List<AccessibilityNodeInfo> all(Predicate<AccessibilityNodeInfo> wanted) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        AccessibilityNodeInfo root = ui.getRootInActiveWindow();
        long until = SystemClock.uptimeMillis() + PATIENCE;
        while (root == null && SystemClock.uptimeMillis() < until) {
            SystemClock.sleep(50);
            root = ui.getRootInActiveWindow();
        }
        if (root != null && APP.contentEquals(root.getPackageName())) {
            collect(root, wanted, found);
        }
        return found;
    }

    private static void collect(AccessibilityNodeInfo node, Predicate<AccessibilityNodeInfo> wanted,
            List<AccessibilityNodeInfo> found) {
        if (wanted.test(node)) {
            found.add(node);
        }
        for (int at = 0; at < node.getChildCount(); at++) {
            AccessibilityNodeInfo child = node.getChild(at);
            if (child != null) {
                collect(child, wanted, found);
            }
        }
    }

    private List<AccessibilityNodeInfo> readable() {
        return all(node -> node.getText() != null);
    }

    private AccessibilityNodeInfo first(Predicate<AccessibilityNodeInfo> wanted) {
        List<AccessibilityNodeInfo> found = all(wanted);
        return found.isEmpty() ? null : found.get(0);
    }

    private AccessibilityNodeInfo find(String text) {
        return first(node -> node.getText() != null && text(node).equals(text));
    }

    private AccessibilityNodeInfo field() {
        return first(AccessibilityNodeInfo::isEditable);
    }

    private AccessibilityNodeInfo list() {
        return first(AccessibilityNodeInfo::isScrollable);
    }

    private List<AccessibilityNodeInfo> rows() {
        return all(node -> node.isClickable() && node.getParent().isScrollable());
    }

    private void check(String what, boolean holds) {
        if (!holds) {
            throw new AssertionError("not so: " + what);
        }
        said.append("  ").append(what).append('\n');
    }

    private void same(String what, String expected, String found) {
        if (!found.equals(expected)) {
            throw new AssertionError(what + " " + expected + ", and not " + found);
        }
        said.append("  ").append(what).append(' ').append(found).append('\n');
    }

    private AccessibilityNodeInfo await(String what, Supplier<AccessibilityNodeInfo> look) {
        long until = SystemClock.uptimeMillis() + PATIENCE;
        while (SystemClock.uptimeMillis() < until) {
            AccessibilityNodeInfo found = look.get();
            if (found != null) {
                return found;
            }
            SystemClock.sleep(50);
        }
        throw new AssertionError("no sign of " + what);
    }

    /** Waits for the app to say nothing for so many milliseconds, as tools do before they act. */
    private boolean comesToRest(long silence) {
        try {
            ui.waitForIdle(silence, PATIENCE);
            return true;
        } catch (TimeoutException neverSilent) {
            return false;
        }
    }

    private void awaitText(String text) {
        await("the text " + text, () -> text(field()).equals(text) ? field() : null);
    }

    private void forget() {
        synchronized (heard) {
            heard.clear();
        }
    }

    private AccessibilityEvent hear(String what, int type, Predicate<AccessibilityEvent> wanted) {
        long until = SystemClock.uptimeMillis() + PATIENCE;
        while (SystemClock.uptimeMillis() < until) {
            synchronized (heard) {
                for (AccessibilityEvent event : heard) {
                    if (event.getEventType() == type && wanted.test(event)) {
                        return event;
                    }
                }
            }
            SystemClock.sleep(20);
        }
        throw new AssertionError("nothing was said of " + what);
    }

    private String describe() {
        StringBuilder seen = new StringBuilder("On the screen:\n");
        for (AccessibilityNodeInfo node : all(node -> true)) {
            seen.append("  ").append(node.getClassName()).append(' ').append(node.getText())
                    .append(' ').append(bounds(node).toShortString()).append('\n');
        }
        return seen.toString();
    }
}
