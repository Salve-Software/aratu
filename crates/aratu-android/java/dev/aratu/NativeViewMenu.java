package dev.aratu;

import android.graphics.Point;
import android.graphics.Rect;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;

/** Shows the text toolbar of a native view in the window, which has room for it. */
final class NativeViewMenu extends ActionMode.Callback2 {
    private final NativeViewHost host;
    private final View child;
    private final ActionMode.Callback callback;

    NativeViewMenu(NativeViewHost host, View child, ActionMode.Callback callback) {
        this.host = host;
        this.child = child;
        this.callback = callback;
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return callback.onCreateActionMode(mode, menu);
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        return callback.onPrepareActionMode(mode, menu);
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        return callback.onActionItemClicked(mode, item);
    }

    @Override
    public void onDestroyActionMode(ActionMode mode) {
        callback.onDestroyActionMode(mode);
    }

    @Override
    public void onGetContentRect(ActionMode mode, View window, Rect rect) {
        if (callback instanceof ActionMode.Callback2) {
            ((ActionMode.Callback2) callback).onGetContentRect(mode, child, rect);
        } else {
            rect.set(0, 0, child.getWidth(), child.getHeight());
        }
        host.root.offsetDescendantRectToMyCoords(child, rect);
        Point position = host.positionInWindow();
        rect.offset(position.x, position.y);
    }
}
