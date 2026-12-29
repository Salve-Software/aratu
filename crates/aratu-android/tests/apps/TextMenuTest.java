package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.util.ArrayList;
import java.util.List;

/** Selects a word in a field of the `form` example, and shares it with another app. */
public final class TextMenuTest extends AppTest {
    private static final String WORD = "tide";
    private static final long HOLD_MILLIS = 800;
    private static final long SHEET_MILLIS = 800;

    public TextMenuTest() {
        super("dev.aratu.form");
    }

    @Override
    protected void runTests() {
        readAllWindows();
        openApp();
        AccessibilityNodeInfo field =
                waitFor("the field", () -> findFirst(AccessibilityNodeInfo::isEditable));
        Bundle text = new Bundle();
        text.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, WORD);
        check("a word is written",
                field.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text));
        hold(boundsOf(field));
        waitFor("the menu of the word", () -> findInAll("Share"));
        check("it may be cut and copied too",
                findInAll("Cut") != null && findInAll("Copy") != null);
        waitFor("a menu that takes a tap", () -> click(findInAll("Share")) ? field : null);
        waitFor("the apps that take it", () -> {
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            return root == null || app.contentEquals(root.getPackageName()) ? null : root;
        });
        waitFor("the word that they get", () -> findInAll(WORD));
        waitFor("the app again", this::goBackToField);
        check("the menu is gone", findInAll("Cut") == null);
    }

    // A sheet that is still coming in does not hear of the way back.
    private AccessibilityNodeInfo goBackToField() {
        AccessibilityNodeInfo field = findFirst(AccessibilityNodeInfo::isEditable);
        if (field == null) {
            ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
            SystemClock.sleep(SHEET_MILLIS);
        }
        return field;
    }

    private void hold(Rect field) {
        float x = field.left + field.height() / 2f;
        long start = SystemClock.uptimeMillis();
        send(MotionEvent.ACTION_DOWN, start, x, field.centerY());
        SystemClock.sleep(HOLD_MILLIS);
        send(MotionEvent.ACTION_UP, start, x, field.centerY());
    }

    // A button of the menu has its name in a text inside.
    private static boolean click(AccessibilityNodeInfo node) {
        AccessibilityNodeInfo button = node;
        while (button != null && !button.isClickable()) {
            button = button.getParent();
        }
        return button != null && button.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private AccessibilityNodeInfo findInAll(String text) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            AccessibilityNodeInfo root = window.getRoot();
            if (root != null) {
                collect(root, node -> textOf(node).equals(text), found);
            }
        }
        return found.isEmpty() ? null : found.get(0);
    }
}
