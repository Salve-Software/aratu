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
 * A view over the window that shows nothing: accessibility services find in it what native code
 * says is on screen. Nothing is said while no service is on.
 */
final class Reader extends View {
    private static final int NOTHING = -2;
    private static final int ACTIVATE = 0;
    private static final int PAGE_BACK = 1;
    private static final int PAGE_ON = 2;
    private static final int REVEAL = 3;
    private static final int WRITE = 4;
    private static final int STEP_UP = 5;
    private static final int STEP_DOWN = 6;

    private final Editor editor;
    private final AccessibilityManager services;
    private final AccessibilityStateChangeListener listener = Native::reading;
    private final Nodes nodes;
    private Item[] items = {};
    private int read = NOTHING;
    /** Whether what was read went away with the screen it was on, for the next one to be read. */
    private boolean lost;
    private int hovered = NOTHING;
    private int stepped = NOTHING;
    private int step;

    Reader(Context context, Editor editor) {
        super(context);
        this.editor = editor;
        nodes = new Nodes(this, editor);
        editor.setSeen(nodes);
        services = context.getSystemService(AccessibilityManager.class);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
    }

    void listen() {
        services.addAccessibilityStateChangeListener(listener);
        Native.reading(services.isEnabled());
    }

    @Override
    protected void onDetachedFromWindow() {
        services.removeAccessibilityStateChangeListener(listener);
        super.onDetachedFromWindow();
    }

    void show(int[] facts, String[] words, boolean screen) {
        Map<Integer, Item> before = new HashMap<>();
        for (Item item : items) {
            before.put(item.number, item);
        }
        Item[] now = new Item[facts.length / Item.FACTS];
        for (int at = 0; at < now.length; at++) {
            now[at] = new Item(at, facts, words);
        }
        items = now;
        if (read != NOTHING && item(read) == null) {
            lost = true;
            read = NOTHING;
            Native.marked(NOTHING, 0, 0);
        }
        AccessibilityEvent changed =
                new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
        changed.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
        changed.setSource(this);
        send(changed);
        for (Item item : now) {
            follow(before.get(item.number), item);
        }
        if (screen && now.length > 0 && (read != NOTHING || lost)) {
            lost = false;
            AccessibilityEvent came =
                    new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED);
            came.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_PANE_APPEARED);
            came.setSource(this);
            send(came);
            act(now[0], AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null);
        }
    }

    /** Tells what services follow besides what is on screen: focus, scrolling and writing. */
    private void follow(Item before, Item now) {
        if (now.isFocused() && (before == null || !before.isFocused())) {
            tell(now, AccessibilityEvent.TYPE_VIEW_FOCUSED);
        } else if (now.isFocused()) {
            if (!now.value.equals(before.value)) {
                send(written(before.value, now));
            }
            if (now.anchor != before.anchor || now.cursor != before.cursor) {
                send(selected(now));
            }
        } else if (before != null && now.scrolled != before.scrolled) {
            AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_SCROLLED);
            event.setScrollable(true);
            if (now.isAcross()) {
                event.setScrollX(now.scrolled);
                event.setMaxScrollX(now.extent);
                event.setScrollDeltaX(now.scrolled - before.scrolled);
            } else {
                event.setScrollY(now.scrolled);
                event.setMaxScrollY(now.extent);
                event.setScrollDeltaY(now.scrolled - before.scrolled);
            }
            send(event);
        }
    }

    private AccessibilityEvent written(String before, Item now) {
        String text = now.value;
        int most = Math.min(before.length(), text.length());
        int from = 0;
        while (from < most && before.charAt(from) == text.charAt(from)) {
            from++;
        }
        int after = 0;
        while (after < most - from
                && before.charAt(before.length() - 1 - after)
                        == text.charAt(text.length() - 1 - after)) {
            after++;
        }
        AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
        event.setFromIndex(from);
        event.setRemovedCount(before.length() - from - after);
        event.setAddedCount(text.length() - from - after);
        event.setBeforeText(before);
        event.getText().add(text);
        event.setPassword(now.isSecret());
        return event;
    }

    private AccessibilityEvent selected(Item item) {
        AccessibilityEvent event =
                about(item, AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED);
        event.setFromIndex(item.anchor);
        event.setToIndex(item.cursor);
        event.setItemCount(item.value.length());
        event.getText().add(item.value);
        event.setPassword(item.isSecret());
        return event;
    }

    Item[] items() {
        return items;
    }

    /** Whether an item is the one a service reads. */
    boolean reads(Item item) {
        return item.number == read;
    }

    /** Where in its text a service is that goes over an item by its parts, or -1. */
    int stepIn(Item item) {
        return item.number == stepped ? step : -1;
    }

    Item item(int number) {
        for (Item item : items) {
            if (item.number == number) {
                return item;
            }
        }
        return null;
    }

    private AccessibilityEvent about(Item item, int type) {
        AccessibilityEvent event = new AccessibilityEvent(type);
        event.setSource(this, item.number);
        event.setClassName(item.type());
        event.setEnabled(true);
        return event;
    }

    private void tell(Item item, int type) {
        if (item != null) {
            AccessibilityEvent event = about(item, type);
            event.getText().add(item.label);
            send(event);
        }
    }

    private void send(AccessibilityEvent event) {
        if (services.isEnabled() && getParent() != null) {
            event.setPackageName(getContext().getPackageName());
            getParent().requestSendAccessibilityEvent(this, event);
        }
    }

    /** With exploring by touch on, a finger comes as a pointer that hovers. */
    @Override
    protected boolean dispatchHoverEvent(MotionEvent event) {
        int under = NOTHING;
        if (event.getAction() != MotionEvent.ACTION_HOVER_EXIT) {
            for (Item item : items) {
                if (item.frame.contains((int) event.getX(), (int) event.getY())) {
                    under = item.number;
                }
            }
        }
        if (under != hovered) {
            Item before = item(hovered);
            hovered = under;
            tell(item(under), AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
            tell(before, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
        }
        return under != NOTHING || super.dispatchHoverEvent(event);
    }

    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return nodes;
    }

    /** Does what a service asks of an item. */
    boolean act(Item item, int action, Bundle how) {
        switch (action) {
            case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                Item before = item(read);
                read = item.number;
                lost = false;
                mark(item);
                tell(before, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
                return true;
            case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                if (read == item.number) {
                    read = NOTHING;
                    Native.marked(item.number, 0, 0);
                }
                tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                return true;
            case AccessibilityNodeInfo.ACTION_CLICK:
                Native.asked(item.number, ACTIVATE, "");
                tell(item, AccessibilityEvent.TYPE_VIEW_CLICKED);
                return true;
            case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD:
            case android.R.id.accessibilityActionScrollUp:
            case android.R.id.accessibilityActionScrollLeft:
                Native.asked(item.number, item.steps() ? STEP_DOWN : PAGE_BACK, "");
                return true;
            case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD:
            case android.R.id.accessibilityActionScrollDown:
            case android.R.id.accessibilityActionScrollRight:
                Native.asked(item.number, item.steps() ? STEP_UP : PAGE_ON, "");
                return true;
            case android.R.id.accessibilityActionShowOnScreen:
                Native.asked(item.number, REVEAL, "");
                return true;
            case AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY:
                return step(item, how, true);
            case AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY:
                return step(item, how, false);
            default:
                return item.role == Item.FIELD && write(item, action, how);
        }
    }

    /** The system draws no line around what is read in a surface it does not draw. */
    private void mark(Item item) {
        boolean tells = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
        float density = getResources().getDisplayMetrics().density;
        Native.marked(
                item.number,
                tells ? services.getAccessibilityFocusColor() : 0xbf39b500,
                tells ? services.getAccessibilityFocusStrokeWidth() : Math.round(4 * density));
    }

    private boolean write(Item item, int action, Bundle how) {
        if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
            CharSequence text = how.getCharSequence(
                    AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
            Native.asked(item.number, WRITE, text == null ? "" : text.toString());
            return true;
        } else if (!item.isFocused()) {
            return false;
        }
        switch (action) {
            case AccessibilityNodeInfo.ACTION_SET_SELECTION:
                String from = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT;
                String to = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT;
                int end = editor.cursor();
                editor.select(how.getInt(from, end), how.getInt(to, end));
                return true;
            case AccessibilityNodeInfo.ACTION_CUT:
                return editor.act(android.R.id.cut);
            case AccessibilityNodeInfo.ACTION_COPY:
                return editor.act(android.R.id.copy);
            case AccessibilityNodeInfo.ACTION_PASTE:
                return editor.act(android.R.id.paste);
            case android.R.id.accessibilityActionImeEnter:
                Native.submitted();
                return true;
            default:
                return false;
        }
    }

    /** Goes over a character, a word or a paragraph of an item, which is then said. */
    private boolean step(Item item, Bundle how, boolean on) {
        String text = item.text();
        int unit = how.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT);
        int from = on ? 0 : text.length();
        if (item.isFocused()) {
            from = Math.min(editor.cursor(), text.length());
        } else if (item.number == stepped) {
            from = Math.min(step, text.length());
        }
        int[] part = TextUnits.next(text, unit, from, on);
        if (part == null) {
            return false;
        }
        int to = on ? part[1] : part[0];
        if (item.isFocused()) {
            boolean extend = how.getBoolean(
                    AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN);
            editor.select(extend ? editor.anchor() : to, to);
        } else {
            stepped = item.number;
            step = to;
        }
        AccessibilityEvent event = about(
                item, AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY);
        event.getText().add(text);
        event.setFromIndex(part[0]);
        event.setToIndex(part[1]);
        event.setMovementGranularity(unit);
        event.setAction(on
                ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
        send(event);
        return true;
    }
}
