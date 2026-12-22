package dev.aratu;

import android.graphics.Point;
import android.graphics.Rect;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;

/** The menu of something selected in a native view, which only the window has room for. */
final class NativeViewMenu extends ActionMode.Callback2 {
    private final NativeViewHost host;
    private final View child;
    private final ActionMode.Callback own;

    NativeViewMenu(NativeViewHost host, View child, ActionMode.Callback own) {
        this.host = host;
        this.child = child;
        this.own = own;
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return own.onCreateActionMode(mode, menu);
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        return own.onPrepareActionMode(mode, menu);
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        return own.onActionItemClicked(mode, item);
    }

    @Override
    public void onDestroyActionMode(ActionMode mode) {
        own.onDestroyActionMode(mode);
    }

    @Override
    public void onGetContentRect(ActionMode mode, View window, Rect around) {
        if (own instanceof ActionMode.Callback2) {
            ((ActionMode.Callback2) own).onGetContentRect(mode, child, around);
        } else {
            around.set(0, 0, child.getWidth(), child.getHeight());
        }
        host.root.offsetDescendantRectToMyCoords(child, around);
        Point corner = host.corner();
        around.offset(corner.x, corner.y);
    }
}
