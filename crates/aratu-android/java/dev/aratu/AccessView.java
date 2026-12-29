package dev.aratu;

import android.content.Context;
import android.os.Build;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityManager.AccessibilityStateChangeListener;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;

import java.util.HashMap;
import java.util.Map;

/**
 * An empty view over the window that exposes the elements drawn by native code to accessibility
 * services.
 */
final class AccessView extends View {
    private static final int NO_ID = -2;

    private static final int ACTIVATE = 0;
    private static final int SCROLL_BACKWARD = 1;
    private static final int SCROLL_FORWARD = 2;
    private static final int REVEAL = 3;
    private static final int SET_TEXT = 4;
    private static final int INCREMENT = 5;
    private static final int DECREMENT = 6;
    private static final int FIRST_NAMED = 7;

    // Above the actions of the system, and below the identifiers of resources.
    static final int FIRST_NAMED_ACTION = 0x0f00_0000;

    private static final int DEFAULT_FOCUS_COLOR = 0xbf39b500;
    private static final int DEFAULT_FOCUS_WIDTH_DP = 4;

    private final Native app;
    private final Editor editor;
    private final AccessibilityManager accessibility;
    private final AccessibilityStateChangeListener listener;
    private final AccessNodeProvider nodes;
    private AccessItem[] items = {};
    private int focusedId = NO_ID;
    private boolean lostFocus;
    private int hoveredId = NO_ID;
    private int traversedId = NO_ID;
    private int traversalPosition;

    AccessView(Context context, Native app, Editor editor) {
        super(context);
        this.app = app;
        this.editor = editor;
        listener = app::accessibilityChanged;
        nodes = new AccessNodeProvider(this, editor);
        editor.setAccessNodes(nodes);
        accessibility = context.getSystemService(AccessibilityManager.class);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        accessibility.addAccessibilityStateChangeListener(listener);
        reportState();
    }

    void reportState() {
        app.accessibilityChanged(accessibility.isEnabled());
    }

    // Any thread may ask.
    boolean isExploredByTouch() {
        return accessibility.isTouchExplorationEnabled();
    }

    @Override
    protected void onDetachedFromWindow() {
        accessibility.removeAccessibilityStateChangeListener(listener);
        super.onDetachedFromWindow();
    }

    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return nodes;
    }

    AccessItem[] items() {
        return items;
    }

    AccessItem item(int id) {
        for (AccessItem item : items) {
            if (item.id == id) {
                return item;
            }
        }
        return null;
    }

    int indexOf(AccessItem item) {
        for (int index = 0; index < items.length; index++) {
            if (items[index] == item) {
                return index;
            }
        }
        return AccessItem.NONE;
    }

    boolean hasAccessibilityFocus(AccessItem item) {
        return item.id == focusedId;
    }

    int traversalPosition(AccessItem item) {
        return item.id == traversedId ? traversalPosition : AccessItem.NONE;
    }

    void update(int[] numbers, String[] texts, boolean isNewScreen) {
        Map<Integer, AccessItem> previous = new HashMap<>();
        for (AccessItem item : items) {
            previous.put(item.id, item);
        }
        items = new AccessItem[numbers.length / AccessItem.NUMBERS];
        for (int index = 0; index < items.length; index++) {
            items[index] = new AccessItem(index, numbers, texts);
        }
        if (focusedId != NO_ID && item(focusedId) == null) {
            lostFocus = true;
            focusedId = NO_ID;
            app.focusRingChanged(NO_ID, 0, 0);
        }
        sendContentChanged();
        for (AccessItem item : items) {
            sendChanges(previous.get(item.id), item);
        }
        if (isNewScreen && items.length > 0 && (focusedId != NO_ID || lostFocus)) {
            lostFocus = false;
            sendPaneAppeared();
            perform(items[0], AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null);
        }
    }

    private void sendContentChanged() {
        AccessibilityEvent event =
                new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
        event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
        event.setSource(this);
        send(event);
    }

    private void sendPaneAppeared() {
        AccessibilityEvent event =
                new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED);
        event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_PANE_APPEARED);
        event.setSource(this);
        send(event);
    }

    private void sendChanges(AccessItem before, AccessItem item) {
        if (item.isFocused() && (before == null || !before.isFocused())) {
            sendLabel(item, AccessibilityEvent.TYPE_VIEW_FOCUSED);
        } else if (item.isFocused()) {
            if (!item.value.equals(before.value)) {
                sendTextChanged(before.value, item);
            }
            if (item.selectionAnchor != before.selectionAnchor
                    || item.selectionCursor != before.selectionCursor) {
                sendSelectionChanged(item);
            }
        } else if (before != null && item.scrollOffset != before.scrollOffset) {
            sendScrolled(item, item.scrollOffset - before.scrollOffset);
        }
    }

    private void sendScrolled(AccessItem item, int delta) {
        AccessibilityEvent event = eventFor(item, AccessibilityEvent.TYPE_VIEW_SCROLLED);
        event.setScrollable(true);
        if (item.isHorizontal()) {
            event.setScrollX(item.scrollOffset);
            event.setMaxScrollX(item.maxScrollOffset);
            event.setScrollDeltaX(delta);
        } else {
            event.setScrollY(item.scrollOffset);
            event.setMaxScrollY(item.maxScrollOffset);
            event.setScrollDeltaY(delta);
        }
        send(event);
    }

    private void sendTextChanged(String before, AccessItem item) {
        String text = item.value;
        int prefix = TextUnits.commonPrefix(before, text);
        int suffix = TextUnits.commonSuffix(before, text, prefix);
        AccessibilityEvent event = eventFor(item, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
        event.setFromIndex(prefix);
        event.setRemovedCount(before.length() - prefix - suffix);
        event.setAddedCount(text.length() - prefix - suffix);
        event.setBeforeText(before);
        event.getText().add(text);
        event.setPassword(item.isPassword());
        send(event);
    }

    private void sendSelectionChanged(AccessItem item) {
        AccessibilityEvent event =
                eventFor(item, AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED);
        event.setFromIndex(item.selectionAnchor);
        event.setToIndex(item.selectionCursor);
        event.setItemCount(item.value.length());
        event.getText().add(item.value);
        event.setPassword(item.isPassword());
        send(event);
    }

    private void sendLabel(AccessItem item, int type) {
        if (item != null) {
            AccessibilityEvent event = eventFor(item, type);
            event.getText().add(item.label);
            send(event);
        }
    }

    private AccessibilityEvent eventFor(AccessItem item, int type) {
        AccessibilityEvent event = new AccessibilityEvent(type);
        event.setSource(this, item.id);
        event.setClassName(item.className());
        event.setEnabled(true);
        return event;
    }

    private void send(AccessibilityEvent event) {
        if (accessibility.isEnabled() && getParent() != null) {
            event.setPackageName(getContext().getPackageName());
            getParent().requestSendAccessibilityEvent(this, event);
        }
    }

    // Explore by touch reports the finger as a hovering pointer.
    @Override
    protected boolean dispatchHoverEvent(MotionEvent event) {
        int id = NO_ID;
        if (event.getAction() != MotionEvent.ACTION_HOVER_EXIT) {
            for (AccessItem item : items) {
                if (item.frame.contains((int) event.getX(), (int) event.getY())) {
                    id = item.id;
                }
            }
        }
        if (id != hoveredId) {
            AccessItem left = item(hoveredId);
            hoveredId = id;
            sendLabel(item(id), AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
            sendLabel(left, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
        }
        return id != NO_ID || super.dispatchHoverEvent(event);
    }

    boolean perform(AccessItem item, int action, Bundle arguments) {
        switch (action) {
            case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                moveAccessibilityFocus(item);
                return true;
            case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                clearAccessibilityFocus(item);
                return true;
            case AccessibilityNodeInfo.ACTION_CLICK:
                app.accessibilityAction(item.id, ACTIVATE, "");
                sendLabel(item, AccessibilityEvent.TYPE_VIEW_CLICKED);
                return true;
            case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD:
            case android.R.id.accessibilityActionScrollUp:
                return scroll(item, false);
            case android.R.id.accessibilityActionScrollLeft:
                return scroll(item, item.isMirrored());
            case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD:
            case android.R.id.accessibilityActionScrollDown:
                return scroll(item, true);
            case android.R.id.accessibilityActionScrollRight:
                return scroll(item, !item.isMirrored());
            case android.R.id.accessibilityActionShowOnScreen:
                app.accessibilityAction(item.id, REVEAL, "");
                return true;
            case AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY:
                return traverse(item, arguments, true);
            case AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY:
                return traverse(item, arguments, false);
            default:
                return performNamed(item, action - FIRST_NAMED_ACTION)
                        || item.role == AccessItem.TEXT_FIELD && edit(item, action, arguments);
        }
    }

    private boolean scroll(AccessItem item, boolean isForward) {
        int step = item.isAdjustable()
                ? (isForward ? INCREMENT : DECREMENT)
                : (isForward ? SCROLL_FORWARD : SCROLL_BACKWARD);
        app.accessibilityAction(item.id, step, "");
        return true;
    }

    private boolean performNamed(AccessItem item, int index) {
        boolean isThere = index >= 0 && index < item.actions.length;
        if (isThere) {
            app.accessibilityAction(item.id, FIRST_NAMED + index, "");
        }
        return isThere;
    }

    private void moveAccessibilityFocus(AccessItem item) {
        AccessItem before = item(focusedId);
        focusedId = item.id;
        lostFocus = false;
        showFocusRing(item);
        sendLabel(before, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
        sendLabel(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
    }

    private void clearAccessibilityFocus(AccessItem item) {
        if (focusedId == item.id) {
            focusedId = NO_ID;
            app.focusRingChanged(item.id, 0, 0);
        }
        sendLabel(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
    }

    // The system only draws the ring over its own views, so native code draws this one.
    private void showFocusRing(AccessItem item) {
        boolean hasSettings = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
        float density = getResources().getDisplayMetrics().density;
        app.focusRingChanged(
                item.id,
                hasSettings ? accessibility.getAccessibilityFocusColor() : DEFAULT_FOCUS_COLOR,
                hasSettings
                        ? accessibility.getAccessibilityFocusStrokeWidth()
                        : Math.round(DEFAULT_FOCUS_WIDTH_DP * density));
    }

    private boolean edit(AccessItem item, int action, Bundle arguments) {
        if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
            CharSequence text = arguments.getCharSequence(
                    AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
            app.accessibilityAction(item.id, SET_TEXT, text == null ? "" : text.toString());
            return true;
        } else if (!item.isFocused()) {
            return action == AccessibilityNodeInfo.ACTION_FOCUS && focus(item);
        }
        switch (action) {
            case AccessibilityNodeInfo.ACTION_CLEAR_FOCUS:
                app.focusLost();
                return true;
            case AccessibilityNodeInfo.ACTION_SET_SELECTION:
                String start = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT;
                String end = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT;
                int cursor = editor.cursor();
                editor.select(arguments.getInt(start, cursor), arguments.getInt(end, cursor));
                return true;
            case AccessibilityNodeInfo.ACTION_CUT:
                return editor.perform(android.R.id.cut);
            case AccessibilityNodeInfo.ACTION_COPY:
                return editor.perform(android.R.id.copy);
            case AccessibilityNodeInfo.ACTION_PASTE:
                return editor.perform(android.R.id.paste);
            case android.R.id.accessibilityActionImeEnter:
                app.textSubmitted();
                return true;
            default:
                return false;
        }
    }

    private boolean focus(AccessItem item) {
        app.accessibilityAction(item.id, ACTIVATE, "");
        return item.isEnabled();
    }

    private boolean traverse(AccessItem item, Bundle arguments, boolean forward) {
        String text = item.text();
        int granularity =
                arguments.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT);
        int[] unit = TextUnits.next(text, granularity, traversalStart(item, forward), forward);
        if (unit == null) {
            return false;
        }
        int position = forward ? unit[1] : unit[0];
        if (item.isFocused()) {
            boolean extend = arguments.getBoolean(
                    AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN);
            editor.select(extend ? editor.anchor() : position, position);
        } else {
            traversedId = item.id;
            traversalPosition = position;
        }
        AccessibilityEvent event = eventFor(
                item, AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY);
        event.getText().add(text);
        event.setFromIndex(unit[0]);
        event.setToIndex(unit[1]);
        event.setMovementGranularity(granularity);
        event.setAction(forward
                ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
        send(event);
        return true;
    }

    private int traversalStart(AccessItem item, boolean forward) {
        int length = item.text().length();
        if (item.isFocused()) {
            return Math.min(editor.cursor(), length);
        } else if (item.id == traversedId) {
            return Math.min(traversalPosition, length);
        }
        return forward ? 0 : length;
    }
}
