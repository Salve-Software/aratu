package dev.aratu;

import android.graphics.Rect;
import android.os.Bundle;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityNodeInfo.CollectionInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo;
import android.view.accessibility.AccessibilityNodeProvider;

/** What is on screen as nodes of the system, for the services that read it. */
final class Nodes extends AccessibilityNodeProvider {
    private static final int UNITS = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER
            | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD
            | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH;

    private final Reader reader;
    private final Editor editor;

    Nodes(Reader reader, Editor editor) {
        this.reader = reader;
        this.editor = editor;
    }

    @Override
    public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
        if (number == HOST_VIEW_ID) {
            return whole();
        }
        Item item = reader.item(number);
        return item == null ? null : node(item);
    }

    @Override
    public boolean performAction(int number, int action, Bundle arguments) {
        Item item = reader.item(number);
        return item == null
                ? reader.performAccessibilityAction(action, arguments)
                : reader.act(item, action, arguments == null ? Bundle.EMPTY : arguments);
    }

    @Override
    public AccessibilityNodeInfo findFocus(int focus) {
        boolean reads = focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY;
        for (Item item : reader.items()) {
            if (reads ? reader.reads(item) : item.isFocused()) {
                return node(item);
            }
        }
        return null;
    }

    private AccessibilityNodeInfo whole() {
        AccessibilityNodeInfo node = new AccessibilityNodeInfo(reader);
        reader.onInitializeAccessibilityNodeInfo(node);
        addInside(node, -1);
        return node;
    }

    private void addInside(AccessibilityNodeInfo node, int place) {
        for (Item item : reader.items()) {
            if (item.inside == place) {
                node.addChild(reader, item.number);
            }
        }
    }

    private AccessibilityNodeInfo node(Item item) {
        AccessibilityNodeInfo node = new AccessibilityNodeInfo(reader, item.number);
        if (item.inside < 0) {
            node.setParent(reader);
        } else {
            node.setParent(reader, reader.items()[item.inside].number);
        }
        node.setPackageName(reader.getContext().getPackageName());
        node.setClassName(item.type());
        node.setEnabled(true);
        node.setVisibleToUser(reader.getGlobalVisibleRect(new Rect()));
        int[] corner = new int[2];
        reader.getLocationOnScreen(corner);
        Rect frame = new Rect(item.frame);
        frame.offset(corner[0], corner[1]);
        node.setBoundsInScreen(frame);
        node.setAccessibilityFocused(reader.reads(item));
        node.addAction(reader.reads(item)
                ? AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                : AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        if (item.role == Item.SCROLLS) {
            describeScroll(node, item);
        } else {
            describe(node, item);
        }
        return node;
    }

    private void describeScroll(AccessibilityNodeInfo node, Item item) {
        node.setScrollable(true);
        if (item.rows >= 0) {
            node.setCollectionInfo(CollectionInfo.obtain(item.rows, 1, false));
        }
        if (item.scrolled > 0) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
            node.addAction(item.isAcross()
                    ? AccessibilityAction.ACTION_SCROLL_LEFT
                    : AccessibilityAction.ACTION_SCROLL_UP);
        }
        if (item.scrolled < item.extent) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
            node.addAction(item.isAcross()
                    ? AccessibilityAction.ACTION_SCROLL_RIGHT
                    : AccessibilityAction.ACTION_SCROLL_DOWN);
        }
        for (int at = 0; at < reader.items().length; at++) {
            if (reader.items()[at] == item) {
                addInside(node, at);
            }
        }
    }

    private void describe(AccessibilityNodeInfo node, Item item) {
        boolean acts = (item.role == Item.BUTTON && !item.steps() || item.role == Item.FIELD)
                && !item.isOff();
        node.setEnabled(!item.isOff());
        node.setSelected(item.isPicked());
        if (item.index >= 0) {
            node.setCollectionItemInfo(
                    CollectionItemInfo.obtain(item.index, 1, 0, 1, false));
        }
        node.setCheckable(item.isCheckable());
        node.setChecked(item.isChecked());
        if (item.steps() && !item.isOff()) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
            node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
        }
        node.setScreenReaderFocusable(true);
        node.setHeading(item.role == Item.HEADER);
        node.setFocusable(acts);
        node.setClickable(acts);
        node.addAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN);
        if (acts) {
            node.addAction(AccessibilityAction.ACTION_CLICK);
        }
        if (item.role == Item.FIELD) {
            node.setEditable(true);
            node.setFocused(item.isFocused());
            node.setPassword(item.isSecret());
            node.setMultiLine(item.hasLines());
            node.setHintText(item.label);
            node.setShowingHintText(item.value.isEmpty());
            node.setText(item.value.isEmpty() ? item.label : item.value);
            node.addAction(AccessibilityAction.ACTION_SET_TEXT);
        } else if (item.role == Item.IMAGE) {
            node.setContentDescription(item.label);
        } else {
            node.setText(item.label);
        }
        if (item.role != Item.FIELD && !item.value.isEmpty()) {
            node.setStateDescription(item.value);
        }
        if (!item.text().isEmpty()) {
            node.setMovementGranularities(UNITS);
            node.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY);
            node.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
        }
        if (item.isFocused()) {
            describeWriting(node, item);
        } else if (reader.stepIn(item) >= 0) {
            node.setTextSelection(reader.stepIn(item), reader.stepIn(item));
        }
    }

    private void describeWriting(AccessibilityNodeInfo node, Item item) {
        node.setTextSelection(item.anchor, item.cursor);
        node.addAction(AccessibilityAction.ACTION_SET_SELECTION);
        if (editor.can(android.R.id.cut)) {
            node.addAction(AccessibilityAction.ACTION_CUT);
            node.addAction(AccessibilityAction.ACTION_COPY);
        }
        if (editor.can(android.R.id.paste)) {
            node.addAction(AccessibilityAction.ACTION_PASTE);
        }
        if (!item.hasLines()) {
            node.addAction(AccessibilityAction.ACTION_IME_ENTER);
        }
    }
}
