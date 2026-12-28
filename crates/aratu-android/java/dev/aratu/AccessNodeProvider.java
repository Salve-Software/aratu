package dev.aratu;

import android.graphics.Rect;
import android.os.Bundle;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityNodeInfo.CollectionInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo;
import android.view.accessibility.AccessibilityNodeProvider;

/** Describes the elements of an {@link AccessView} as accessibility nodes. */
final class AccessNodeProvider extends AccessibilityNodeProvider {
    private static final int GRANULARITIES = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER
            | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD
            | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH;
    // Where AccessibilityNodeInfoCompat, of AndroidX, has it for TalkBack.
    private static final String ROLE_NAME = "AccessibilityNodeInfo.roleDescription";

    private final AccessView view;
    private final Editor editor;

    AccessNodeProvider(AccessView view, Editor editor) {
        this.view = view;
        this.editor = editor;
    }

    @Override
    public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
        if (id == HOST_VIEW_ID) {
            return rootNode();
        }
        AccessItem item = view.item(id);
        return item == null ? null : node(item);
    }

    @Override
    public boolean performAction(int id, int action, Bundle arguments) {
        AccessItem item = view.item(id);
        return item == null
                ? view.performAccessibilityAction(action, arguments)
                : view.perform(item, action, arguments == null ? Bundle.EMPTY : arguments);
    }

    @Override
    public AccessibilityNodeInfo findFocus(int focus) {
        boolean isAccessibilityFocus = focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY;
        for (AccessItem item : view.items()) {
            if (isAccessibilityFocus ? view.hasAccessibilityFocus(item) : item.isFocused()) {
                return node(item);
            }
        }
        return null;
    }

    private AccessibilityNodeInfo rootNode() {
        AccessibilityNodeInfo node = new AccessibilityNodeInfo(view);
        view.onInitializeAccessibilityNodeInfo(node);
        addChildren(node, AccessItem.NONE);
        return node;
    }

    private void addChildren(AccessibilityNodeInfo node, int parent) {
        for (AccessItem item : view.items()) {
            if (item.parent == parent) {
                node.addChild(view, item.id);
            }
        }
    }

    private AccessibilityNodeInfo node(AccessItem item) {
        AccessibilityNodeInfo node = new AccessibilityNodeInfo(view, item.id);
        if (item.parent == AccessItem.NONE) {
            node.setParent(view);
        } else {
            node.setParent(view, view.items()[item.parent].id);
        }
        node.setPackageName(view.getContext().getPackageName());
        node.setClassName(item.className());
        node.setEnabled(item.isEnabled());
        node.setVisibleToUser(view.getGlobalVisibleRect(new Rect()));
        node.setBoundsInScreen(boundsInScreen(item));
        node.setAccessibilityFocused(view.hasAccessibilityFocus(item));
        node.addAction(view.hasAccessibilityFocus(item)
                ? AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                : AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
        if (item.role == AccessItem.SCROLL) {
            describeScroll(node, item);
        } else if (item.role == AccessItem.TAB_BAR) {
            describeTabBar(node, item);
        } else {
            describeElement(node, item);
        }
        return node;
    }

    private Rect boundsInScreen(AccessItem item) {
        int[] origin = new int[2];
        view.getLocationOnScreen(origin);
        Rect bounds = new Rect(item.frame);
        bounds.offset(origin[0], origin[1]);
        return bounds;
    }

    private void describeScroll(AccessibilityNodeInfo node, AccessItem item) {
        node.setScrollable(true);
        if (item.rowCount != AccessItem.NONE) {
            node.setCollectionInfo(CollectionInfo.obtain(item.rowCount, 1, false));
        }
        if (item.scrollOffset > 0) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
            node.addAction(item.isHorizontal()
                    ? across(item.isMirrored())
                    : AccessibilityAction.ACTION_SCROLL_UP);
        }
        if (item.scrollOffset < item.maxScrollOffset) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
            node.addAction(item.isHorizontal()
                    ? across(!item.isMirrored())
                    : AccessibilityAction.ACTION_SCROLL_DOWN);
        }
        addChildren(node, view.indexOf(item));
    }

    private void describeTabBar(AccessibilityNodeInfo node, AccessItem item) {
        node.setCollectionInfo(CollectionInfo.obtain(
                1, item.rowCount, false, CollectionInfo.SELECTION_MODE_SINGLE));
        addChildren(node, view.indexOf(item));
    }

    private static AccessibilityAction across(boolean toTheRight) {
        return toTheRight
                ? AccessibilityAction.ACTION_SCROLL_RIGHT
                : AccessibilityAction.ACTION_SCROLL_LEFT;
    }

    private void describeElement(AccessibilityNodeInfo node, AccessItem item) {
        boolean takesTaps = item.takesTaps() && !item.isAdjustable();
        boolean isClickable = item.isEnabled() && (takesTaps || item.role == AccessItem.TEXT_FIELD);
        node.setScreenReaderFocusable(true);
        node.setHeading(item.role == AccessItem.HEADER);
        if (!item.roleName.isEmpty()) {
            node.getExtras().putCharSequence(ROLE_NAME, item.roleName);
        }
        node.setFocusable(isClickable);
        node.setClickable(isClickable);
        node.setSelected(item.isSelected());
        node.setCheckable(item.isCheckable());
        node.setChecked(item.isChecked());
        node.addAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN);
        if (isClickable) {
            node.addAction(AccessibilityAction.ACTION_CLICK);
        }
        if (item.isAdjustable() && item.isEnabled()) {
            node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
            node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
        }
        for (int index = 0; index < item.actions.length; index++) {
            node.addAction(new AccessibilityAction(
                    AccessView.FIRST_NAMED_ACTION + index, item.actions[index]));
        }
        if (item.rowIndex != AccessItem.NONE) {
            node.setCollectionItemInfo(item.role == AccessItem.TAB
                    ? CollectionItemInfo.obtain(0, 1, item.rowIndex, 1, false, item.isSelected())
                    : CollectionItemInfo.obtain(item.rowIndex, 1, 0, 1, false));
        }
        describeText(node, item);
    }

    private void describeText(AccessibilityNodeInfo node, AccessItem item) {
        if (item.role == AccessItem.TEXT_FIELD) {
            describeTextField(node, item);
        } else if (item.role == AccessItem.IMAGE) {
            node.setContentDescription(item.label);
        } else {
            node.setText(item.label);
        }
        if (item.role != AccessItem.TEXT_FIELD && !item.value.isEmpty()) {
            node.setStateDescription(item.value);
        }
        if (!item.text().isEmpty()) {
            node.setMovementGranularities(GRANULARITIES);
            node.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY);
            node.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
        }
        int position = view.traversalPosition(item);
        if (!item.isFocused() && position != AccessItem.NONE) {
            node.setTextSelection(position, position);
        }
    }

    private void describeTextField(AccessibilityNodeInfo node, AccessItem item) {
        boolean isEmpty = item.value.isEmpty();
        node.setEditable(true);
        node.setFocused(item.isFocused());
        node.setPassword(item.isPassword());
        node.setMultiLine(item.isMultiline());
        node.setHintText(item.label);
        node.setShowingHintText(isEmpty);
        node.setText(isEmpty ? item.label : item.value);
        node.addAction(AccessibilityAction.ACTION_SET_TEXT);
        if (item.isFocused()) {
            node.addAction(AccessibilityAction.ACTION_CLEAR_FOCUS);
            describeSelection(node, item);
        } else if (item.isEnabled()) {
            node.addAction(AccessibilityAction.ACTION_FOCUS);
        }
    }

    private void describeSelection(AccessibilityNodeInfo node, AccessItem item) {
        node.setTextSelection(item.selectionAnchor, item.selectionCursor);
        node.addAction(AccessibilityAction.ACTION_SET_SELECTION);
        if (editor.canPerform(android.R.id.cut)) {
            node.addAction(AccessibilityAction.ACTION_CUT);
        }
        if (editor.canPerform(android.R.id.copy)) {
            node.addAction(AccessibilityAction.ACTION_COPY);
        }
        if (editor.canPerform(android.R.id.paste)) {
            node.addAction(AccessibilityAction.ACTION_PASTE);
        }
        if (!item.isMultiline()) {
            node.addAction(AccessibilityAction.ACTION_IME_ENTER);
        }
    }
}
