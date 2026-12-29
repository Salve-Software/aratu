package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Types fast in the field for a phone number of the `samples` example, which the app writes in as well.
 */
public final class LettersTest extends AppTest {
    private static final String DIGITS = "11987654321";
    private static final String GROUPS = "(11) 98765-4321";
    private static final int[] PAUSES = {120, 80, 50};
    private static final int ROUNDS = 4;
    private static final long PRESS_MILLIS = 20;

    private Map<Character, Rect> keys = new HashMap<>();

    public LettersTest() {
        super("dev.aratu.samples");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        openApp();
        waitFor("the sample", this::openSample);
        field().performAction(AccessibilityNodeInfo.ACTION_FOCUS);
        waitFor("the focus", () -> field().isFocused() ? field() : null);
        waitFor("the keys", this::findKeys);
        for (int pause : PAUSES) {
            for (int round = 0; round < ROUNDS; round++) {
                write(field(), "");
                waitFor("an empty field", () -> field().isShowingHintText() ? field() : null);
                type(pause);
                waitFor("all digits, " + pause + " ms each", this::whole);
            }
            check("no digit is lost at " + pause + " ms each", true);
        }
    }

    private void type(int pause) {
        long next = SystemClock.uptimeMillis();
        for (char digit : DIGITS.toCharArray()) {
            Rect key = keys.get(digit);
            long start = SystemClock.uptimeMillis();
            send(MotionEvent.ACTION_DOWN, start, key.exactCenterX(), key.exactCenterY());
            SystemClock.sleep(PRESS_MILLIS);
            send(MotionEvent.ACTION_UP, start, key.exactCenterX(), key.exactCenterY());
            next += pause;
            SystemClock.sleep(Math.max(0, next - SystemClock.uptimeMillis()));
        }
    }

    private AccessibilityNodeInfo whole() {
        return textOf(field()).equals(GROUPS) ? field() : null;
    }

    private AccessibilityNodeInfo openSample() {
        AccessibilityNodeInfo row = findText("Phone number");
        if (row != null) {
            row.performAction(AccessibilityNodeInfo.ACTION_CLICK);
        }
        return field();
    }

    private AccessibilityNodeInfo findKeys() {
        List<AccessibilityNodeInfo> all = new ArrayList<>();
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            boolean isKeyboard = window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD;
            if (isKeyboard && window.getRoot() != null) {
                collect(window.getRoot(), node -> node.getContentDescription() != null, all);
            }
        }
        Map<Character, Rect> found = new HashMap<>();
        for (AccessibilityNodeInfo node : all) {
            String name = node.getContentDescription().toString();
            if (name.length() == 1 && Character.isDigit(name.charAt(0))) {
                found.put(name.charAt(0), boundsOf(node));
            }
        }
        boolean areAtRest = found.size() == 10 && found.equals(keys);
        keys = found;
        return areAtRest ? field() : null;
    }

    private AccessibilityNodeInfo field() {
        return findFirst(AccessibilityNodeInfo::isEditable);
    }
}
